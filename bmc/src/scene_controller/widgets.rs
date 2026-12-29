// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

//! Edits of one scene or one widget at a time, as the web app makes them.

use std::collections::BTreeMap;

use bmc_field_schema::MissingValues;
use bmc_widget_manifest::{CredentialKey, Manifest, ParamKey, ParamValue};
use uuid::Uuid;

use super::settings::{WidgetSettings, credential_bindings, widget_params};
use super::{
    SceneController, SceneError, check_placement, kind_held_by, missing_pictures,
    require_slot_grid, viewport_shape,
};
use crate::compositor::{CompositorError, WidgetInstanceKey};
use crate::data::{Account, AccountId};
use crate::scene::{Scene, SceneId, Widget, WidgetId, WidgetPlacement, WidgetPosition};
use crate::widget::{WidgetInfo, setup_card};

/// What a write of a widget does to the record of the settings a preview tried out.
#[derive(Debug, Clone, Copy)]
enum WidgetWrite {
    /// Keeps a settings change, so nothing is put back.
    Save,
    /// Records the widget as it was first, when its scene is previewed.
    Preview,
    /// Puts recorded settings back.
    PutBack,
}

/// Where a widget goes in its scene, and what it is asked to show.
#[derive(Debug, Clone)]
pub(crate) struct WidgetEdit {
    pub(crate) position: WidgetPosition,
    pub(crate) placement: WidgetPlacement,
    pub(crate) settings: WidgetSettings,
}

impl SceneController {
    /// Makes a full screen scene of the widget `uid`, switched on and last in the cycling order.
    pub(crate) async fn add_fullscreen_scene(
        &self,
        uid: Uuid,
        settings: WidgetSettings,
    ) -> Result<SceneId, SceneError> {
        let _edit = self.begin_edit().await?;
        let info = self.installed(uid)?;
        let manifest = &info.manifest;
        self.require_size(&uid, &WidgetPlacement::Fullscreen)?;
        let params = settings.params.unwrap_or_default();
        let typed_params = widget_params(manifest, &params, MissingValues::Default)
            .map_err(SceneError::ParamsRefused)?;
        let requested_bindings = settings.credential_bindings.unwrap_or_default();

        let mut scene = Scene::fullscreen(uid, typed_params);
        for widget in scene.widgets.values_mut() {
            widget.viewport_shape = viewport_shape(&self.capabilities);
            widget.params_version = Some(manifest.version.clone());
        }
        let scene_id = scene.id;

        let registrations = {
            let preview = self.preview.lock().await;
            let mut config = self.config.write().await;
            let accounts = self.secret_store.read().await;
            self.edit_scenes(
                &mut config,
                *preview,
                |config| {
                    Self::require_widget_capacity(config, *preview, scene.widgets.len())?;
                    let typed_bindings =
                        credential_bindings(manifest, &requested_bindings, accounts.accounts())?;
                    for widget in scene.widgets.values_mut() {
                        widget.credential_bindings = typed_bindings.clone();
                    }
                    for widget in scene.widgets.values() {
                        self.require_held_pictures(manifest, &widget.params, None)?;
                    }
                    config.scenes_mut().insert(scene.id, scene);
                    Ok(())
                },
                || SceneError::SaveFailed,
            )
            .await?;
            self.coordinator.enqueue_configured_scene_registrations(
                &config,
                accounts.accounts(),
                scene_id,
            )
        };
        for registration in registrations {
            self.coordinator
                .finish_widget_registration(&self.config, scene_id, registration)
                .await;
        }
        self.refresh_compositor_scenes().await;
        Ok(scene_id)
    }

    /// Makes an empty combined scene, switched on and last in the cycling order.
    pub(crate) async fn add_combined_scene(&self) -> Result<SceneId, SceneError> {
        require_slot_grid(&self.capabilities)?;
        let _edit = self.begin_edit().await?;
        let scene = Scene::combined();
        let scene_id = scene.id;
        {
            let preview = self.preview.lock().await;
            let mut config = self.config.write().await;
            self.edit_scenes(
                &mut config,
                *preview,
                |config| {
                    config.scenes_mut().insert(scene.id, scene);
                    Ok(())
                },
                || SceneError::SaveFailed,
            )
            .await?;
        }
        self.refresh_compositor_scenes().await;
        Ok(scene_id)
    }

    /// Copies the scene `id`, its widgets under new ids, right after it in the cycling order.
    pub(crate) async fn clone_scene(&self, id: SceneId) -> Result<SceneId, SceneError> {
        let _edit = self.begin_edit().await?;
        let preview = self.preview.lock().await;
        let mut config = self.config.write().await;
        let (source_index, mut cloned) = config
            .scenes()
            .get_full(&id)
            .map(|(index, _, scene)| (index, scene.clone()))
            .ok_or(SceneError::SceneNotFound(id))?;
        cloned.id = SceneId::generate();
        cloned.widgets = std::mem::take(&mut cloned.widgets)
            .into_values()
            .map(|widget| {
                let widget = widget.clone_with_new_id();
                (widget.id, widget)
            })
            .collect();
        let cloned_id = cloned.id;
        self.edit_scenes(
            &mut config,
            *preview,
            |config| {
                if cloned.enabled {
                    Self::require_widget_capacity(config, *preview, cloned.widgets.len())?;
                }
                let scenes = config.scenes_mut();
                scenes.insert(cloned.id, cloned);
                let last_index = scenes.len() - 1;
                scenes.move_index(last_index, source_index + 1);
                Ok(())
            },
            || SceneError::SaveFailed,
        )
        .await?;
        let registrations = {
            let accounts = self.secret_store.read().await;
            self.coordinator.enqueue_configured_scene_registrations(
                &config,
                accounts.accounts(),
                cloned_id,
            )
        };
        drop(config);
        drop(preview);
        for registration in registrations {
            self.coordinator
                .finish_widget_registration(&self.config, cloned_id, registration)
                .await;
        }
        self.refresh_compositor_scenes().await;
        Ok(cloned_id)
    }

    /// Adds a widget of type `uid` to the scene `scene_id`; returns the new widget's id.
    pub(crate) async fn add_widget(
        &self,
        scene_id: SceneId,
        uid: Uuid,
        edit: WidgetEdit,
    ) -> Result<WidgetId, SceneError> {
        let _edit = self.begin_edit().await?;
        let info = self.installed(uid)?;
        let manifest = &info.manifest;
        self.require_size(&uid, &edit.placement)?;
        let params = edit.settings.params.unwrap_or_default();
        let typed_params = widget_params(manifest, &params, MissingValues::Default)
            .map_err(SceneError::ParamsRefused)?;
        let mut widget = Widget::new(uid, typed_params, edit.position, edit.placement);
        widget.viewport_shape = viewport_shape(&self.capabilities);
        widget.params_version = Some(manifest.version.clone());
        let widget_id = widget.id;
        let requested_bindings = edit.settings.credential_bindings.unwrap_or_default();

        let registration = {
            let preview = self.preview.lock().await;
            let mut config = self.config.write().await;
            let accounts = self.secret_store.read().await;
            self.edit_scenes(
                &mut config,
                *preview,
                |config| {
                    widget.credential_bindings =
                        credential_bindings(manifest, &requested_bindings, accounts.accounts())?;
                    let capacity = Self::require_widget_capacity(config, *preview, 1);
                    let scene = config
                        .edit_scene(&scene_id)
                        .ok_or(SceneError::SceneNotFound(scene_id))?;
                    check_placement(scene.get(), &widget, None)?;
                    let kind = kind_held_by(scene.get().widgets.values().chain([&widget]));
                    self.require_kind(&kind)?;
                    if scene.get().enabled || *preview == Some(scene_id) {
                        capacity?;
                    }
                    self.require_held_pictures(manifest, &widget.params, None)?;
                    let scene = scene.into_mut();
                    scene.widgets.insert(widget.id, widget.clone());
                    scene.kind = kind;
                    Ok(())
                },
                || SceneError::SaveFailed,
            )
            .await?;
            self.coordinator.enqueue_configured_widget_registration(
                &config,
                accounts.accounts(),
                scene_id,
                widget_id,
            )
        };
        if let Some(registration) = registration {
            self.coordinator
                .finish_widget_registration(&self.config, scene_id, registration)
                .await;
        }
        self.refresh_compositor_scenes().await;
        Ok(widget_id)
    }

    /// Moves, resizes or reconfigures the widget `widget_id` of the scene `scene_id`,
    /// restarting it where its size changed and pushing changed settings to it live.
    /// The edit is saved whole even where the push fails, which the returned error names.
    /// An edit of its settings keeps whatever a preview of them tried out before it.
    pub(crate) async fn update_widget(
        &self,
        scene_id: SceneId,
        widget_id: WidgetId,
        edit: WidgetEdit,
    ) -> Result<Option<CompositorError>, SceneError> {
        self.write_widget(scene_id, widget_id, edit, WidgetWrite::Save)
            .await
    }

    /// [`Self::update_widget`], but tried out only while `scene_id` is previewed:
    /// [`Self::undo_widget_previews`] puts back what the widget held before,
    /// unless `update_widget` keeps a change first. With no preview of the scene open, the edit stays.
    pub(crate) async fn preview_widget_update(
        &self,
        scene_id: SceneId,
        widget_id: WidgetId,
        edit: WidgetEdit,
    ) -> Result<Option<CompositorError>, SceneError> {
        self.write_widget(scene_id, widget_id, edit, WidgetWrite::Preview)
            .await
    }

    /// Puts back the settings of each widget of `scene_id` that a preview changed and nothing kept,
    /// leaving where it sits as it is now.
    pub(crate) async fn undo_widget_previews(&self, scene_id: SceneId) {
        let undone: Vec<Widget> = self
            .previewed
            .lock()
            .await
            .extract_if(|(scene, _), _| *scene == scene_id)
            .map(|(_, widget)| widget)
            .collect();
        for before in undone {
            let at = self
                .config
                .read()
                .await
                .scenes()
                .get(&scene_id)
                .and_then(|scene| scene.widgets.get(&before.id))
                .map(|now| (now.position.clone(), now.placement.clone()));
            let Some((position, placement)) = at else {
                continue;
            };
            let edit = WidgetEdit {
                position,
                placement,
                settings: WidgetSettings {
                    params: Some(
                        before
                            .params
                            .into_iter()
                            .map(|(key, value)| (key.as_str().to_owned(), Ok(value)))
                            .collect(),
                    ),
                    credential_bindings: Some(
                        before
                            .credential_bindings
                            .into_iter()
                            .map(|(slot, account)| (slot.as_str().to_owned(), account.to_string()))
                            .collect(),
                    ),
                },
            };
            match self
                .write_widget(scene_id, before.id, edit, WidgetWrite::PutBack)
                .await
            {
                Ok(None) => {}
                Ok(Some(error)) => {
                    tracing::warn!(%error, widget = %before.id, "the widget missed its put-back settings");
                }
                Err(error) => {
                    tracing::warn!(?error, widget = %before.id, "could not put back a previewed widget");
                }
            }
        }
    }

    async fn write_widget(
        &self,
        scene_id: SceneId,
        widget_id: WidgetId,
        edit: WidgetEdit,
        write: WidgetWrite,
    ) -> Result<Option<CompositorError>, SceneError> {
        let edits_settings =
            edit.settings.params.is_some() || edit.settings.credential_bindings.is_some();
        let _edit = self.begin_edit().await?;
        let (replacement, registration, retry_params, live_error) = {
            let preview = self.preview.lock().await;
            let mut config = self.config.write().await;
            let accounts = self.secret_store.read().await;
            let (update, showing, replaced) = self
                .edit_scenes(
                    &mut config,
                    *preview,
                    |config| {
                        let scene = config
                            .edit_scene(&scene_id)
                            .ok_or(SceneError::SceneNotFound(scene_id))?;
                        let update =
                            self.updated_widget(scene.get(), widget_id, edit, accounts.accounts())?;
                        let kind = kind_held_by(
                            scene
                                .get()
                                .widgets
                                .values()
                                .filter(|widget| widget.id != widget_id)
                                .chain([&update.widget]),
                        );
                        self.require_kind(&kind)?;
                        let showing = scene.get().enabled || *preview == Some(scene_id);
                        let scene = scene.into_mut();
                        let replaced = scene.widgets.insert(widget_id, update.widget.clone());
                        scene.kind = kind;
                        Ok((update, showing, replaced))
                    },
                    || SceneError::SaveFailed,
                )
                .await?;
            // Under the locks that wrote it, so no other write slips between the two.
            self.note_previewed(
                write,
                *preview == Some(scene_id),
                edits_settings,
                (scene_id, widget_id),
                replaced.as_ref(),
            )
            .await;
            // The setup card and the widget it stands in for are two programs: one takes over from the other.
            let swaps_program = replaced.as_ref().is_some_and(|before| {
                self.coordinator.shows_setup_card(before)
                    != self.coordinator.shows_setup_card(&update.widget)
            });
            let restarts = update.placement_changed || swaps_program;
            if let Some(replaced) = replaced {
                self.upload_store
                    .restart_dropped(&replaced.params, &update.widget.params);
            }
            let replacement = if showing && restarts {
                Some(
                    self.coordinator
                        .enqueue_widget_replacement(WidgetInstanceKey::new(widget_id.as_uuid()))
                        .await,
                )
            } else {
                None
            };
            let registration = if restarts {
                self.coordinator.enqueue_configured_widget_registration(
                    &config,
                    accounts.accounts(),
                    scene_id,
                    widget_id,
                )
            } else {
                None
            };
            let (retry_params, live_error) =
                if replacement.is_none() && !swaps_program && update.params_changed {
                    match self.coordinator.update_widget_params(&update.widget) {
                        Ok(()) => (true, None),
                        Err(error) => (false, Some(error)),
                    }
                } else {
                    (false, None)
                };
            (replacement, registration, retry_params, live_error)
        };
        if let Some(cutoff) = replacement {
            cutoff.wait().await;
        }
        if let Some(registration) = registration {
            self.coordinator
                .finish_widget_registration(&self.config, scene_id, registration)
                .await;
        }
        if retry_params {
            self.coordinator
                .retry_pending_widget(&widget_id.to_string())
                .await;
        }
        self.refresh_compositor_scenes().await;
        Ok(live_error)
    }

    /// The widget `widget_id` of `scene` as `edit` leaves it.
    fn updated_widget(
        &self,
        scene: &Scene,
        widget_id: WidgetId,
        edit: WidgetEdit,
        accounts: &indexmap::IndexMap<AccountId, Account>,
    ) -> Result<WidgetUpdate, SceneError> {
        let existing = scene
            .widgets
            .get(&widget_id)
            .ok_or(SceneError::WidgetNotFound(widget_id))?;
        let uid = existing.widget_type_id;
        let info = self.installed(uid)?;
        self.require_size(&uid, &edit.placement)?;
        let params = match edit.settings.params {
            None => existing.params.clone(),
            Some(values) => widget_params(&info.manifest, &values, MissingValues::Reject)
                .map_err(SceneError::ParamsRefused)?,
        };
        let bindings: BTreeMap<CredentialKey, AccountId> = match edit.settings.credential_bindings {
            None => existing.credential_bindings.clone(),
            Some(requested) => credential_bindings(&info.manifest, &requested, accounts)?,
        };
        let params_changed = existing.params != params;
        let widget = Widget {
            id: widget_id,
            position: edit.position,
            placement: edit.placement,
            widget_type_id: uid,
            viewport_shape: viewport_shape(&self.capabilities),
            params,
            params_version: if params_changed {
                Some(info.manifest.version.clone())
            } else {
                existing.params_version.clone()
            },
            credential_bindings: bindings,
        };
        check_placement(scene, &widget, Some(widget_id))?;
        self.require_held_pictures(&info.manifest, &widget.params, Some(&existing.params))?;
        Ok(WidgetUpdate {
            placement_changed: existing.placement != widget.placement,
            params_changed,
            widget,
        })
    }

    /// Takes the widget `widget_id` out of the scene `scene_id` and stops it.
    /// A full screen scene left empty is an empty combined scene, where the display has a slot grid.
    pub(crate) async fn remove_widget(
        &self,
        scene_id: SceneId,
        widget_id: WidgetId,
    ) -> Result<(), SceneError> {
        let _edit = self.begin_edit().await?;
        let stop = {
            let preview = self.preview.lock().await;
            let mut config = self.config.write().await;
            self.edit_scenes(
                &mut config,
                *preview,
                |config| {
                    let scene = config
                        .scenes_mut()
                        .get_mut(&scene_id)
                        .ok_or(SceneError::SceneNotFound(scene_id))?;
                    if !scene.widgets.contains_key(&widget_id) {
                        return Err(SceneError::WidgetNotFound(widget_id));
                    }
                    let kind = kind_held_by(
                        scene
                            .widgets
                            .values()
                            .filter(|widget| widget.id != widget_id),
                    );
                    self.require_kind(&kind)?;
                    scene.widgets.shift_remove(&widget_id);
                    scene.kind = kind;
                    Ok(())
                },
                || SceneError::SaveFailed,
            )
            .await?;
            self.coordinator
                .enqueue_widget_delete(WidgetInstanceKey::new(widget_id.as_uuid()))
                .await
        };
        stop.wait().await;
        self.refresh_compositor_scenes().await;
        Ok(())
    }

    pub(crate) fn installed(&self, uid: Uuid) -> Result<WidgetInfo, SceneError> {
        self.registry
            .get(&uid)
            .ok_or(SceneError::WidgetNotInstalled(uid))
    }

    /// Keeps the settings `before` a preview of the widget `key` on the previewed scene first tried out,
    /// and forgets them once a save edits its settings.
    async fn note_previewed(
        &self,
        write: WidgetWrite,
        on_preview: bool,
        edits_settings: bool,
        key: (SceneId, WidgetId),
        before: Option<&Widget>,
    ) {
        match write {
            WidgetWrite::Preview if on_preview => {
                if let Some(before) = before {
                    self.previewed
                        .lock()
                        .await
                        .entry(key)
                        .or_insert_with(|| before.clone());
                }
            }
            WidgetWrite::Save if edits_settings => {
                self.previewed.lock().await.remove(&key);
            }
            WidgetWrite::Preview | WidgetWrite::Save | WidgetWrite::PutBack => {}
        }
    }

    /// Whether `widget` waits for a required setting its owner has yet to give;
    /// a type no longer installed waits for nothing it could name.
    pub(crate) fn needs_setup(&self, widget: &Widget) -> bool {
        self.registry
            .get(&widget.widget_type_id)
            .is_some_and(|installed| setup_card::needs_setup(widget, &installed.manifest))
    }

    /// Refuses `params` naming a picture the device no longer holds, as [`missing_pictures`] finds them.
    fn require_held_pictures(
        &self,
        manifest: &Manifest,
        params: &BTreeMap<ParamKey, ParamValue>,
        saved: Option<&BTreeMap<ParamKey, ParamValue>>,
    ) -> Result<(), SceneError> {
        let missing = missing_pictures(manifest, params, saved, &self.upload_store);
        if missing.is_empty() {
            Ok(())
        } else {
            Err(SceneError::PicturesGone(missing))
        }
    }
}

/// A widget as an update leaves it, and what the update changed.
struct WidgetUpdate {
    widget: Widget,
    placement_changed: bool,
    params_changed: bool,
}
