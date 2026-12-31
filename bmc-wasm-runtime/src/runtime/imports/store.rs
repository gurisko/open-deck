//! Catalogue browse and widget install, uninstall and update guest imports.
//!
//! Answers reach the guest as system snapshot fields,
//! so a list or a status fires `on_system_update`.

use anyhow::Result;
use bmc_wasm_protocol::FetchRequestId;
use bmc_widget_protocol::{MAX_PACKAGE_FILE_BYTES, PackageFile};
use wasmi::{Caller, Linker};

use crate::host_api::HostState;
use crate::store_request::{
    MAX_STORE_PACKAGE_NAME_BYTES, MAX_STORE_UPDATE_LIST_BYTES, StoreRequest,
};

use super::super::memory::read_string;
use super::guards::forbid_unload;

pub(super) fn register(linker: &mut Linker<HostState>) -> Result<()> {
    linker.func_wrap(
        "env",
        "host_store_list",
        |mut caller: Caller<'_, HostState>| -> u32 {
            if !forbid_unload(&mut caller, "host_store_list") {
                return 0;
            }
            u32::from(send(caller.data(), StoreRequest::ListInstallable))
        },
    )?;
    linker.func_wrap("env", "host_store_install", install)?;
    linker.func_wrap("env", "host_store_install_fetched", install_fetched)?;
    linker.func_wrap("env", "host_store_uninstall", uninstall)?;
    linker.func_wrap("env", "host_store_update", update)?;
    linker.func_wrap("env", "host_store_close", close)?;
    Ok(())
}

/// Asks to be taken off the screen, in answer to a tap: 1 when sent, 0 when refused.
fn close(mut caller: Caller<'_, HostState>) -> u32 {
    if !forbid_unload(&mut caller, "host_store_close") {
        return 0;
    }
    let state = caller.data_mut();
    if state.store_request_sender.is_none() {
        return 0;
    }
    if !state.tap_gate.spend() {
        tracing::warn!("host_store_close refused: not in answer to a tap");
        return 0;
    }
    u32::from(send(state, StoreRequest::Close))
}

/// Asks to install the package under a fresh id: the id, or 0 when refused.
fn install(caller: Caller<'_, HostState>, package_ptr: u32, package_len: u32) -> u32 {
    request_package(
        caller,
        "host_store_install",
        package_ptr,
        package_len,
        |request_id, package| StoreRequest::Install {
            request_id,
            package,
        },
    )
}

/// Asks to install the package archive the fetch `fetch_request_id` kept on the host,
/// taking the body as a decode does: the id, or 0 when refused.
fn install_fetched(mut caller: Caller<'_, HostState>, fetch_request_id: u32) -> u32 {
    if !forbid_unload(&mut caller, "host_store_install_fetched") {
        return 0;
    }
    let Some(fetch_request_id) = FetchRequestId::from_wire(fetch_request_id) else {
        return 0;
    };
    let state = caller.data_mut();
    if state.store_request_sender.is_none() {
        return 0;
    }
    if !state.tap_gate.spend_fetch(fetch_request_id) {
        tracing::warn!("host_store_install_fetched refused: the fetch did not start on a tap");
        return 0;
    }
    let Some(body) = state.active_fetch_bodies.remove(&fetch_request_id) else {
        tracing::warn!("host_store_install_fetched refused: no kept body for the fetch");
        return 0;
    };
    let package = match body.into_bytes() {
        Ok(package) => package,
        Err(error) => {
            tracing::warn!(%error, "host_store_install_fetched refused: the body could not be read");
            return 0;
        }
    };
    if u32::try_from(package.len()).map_or(true, |len| len > MAX_PACKAGE_FILE_BYTES) {
        tracing::warn!(
            bytes = package.len(),
            "host_store_install_fetched refused: over the package file cap"
        );
        return 0;
    }
    let request_id = state.store_request_alloc.alloc();
    if send(
        state,
        StoreRequest::InstallFile {
            request_id,
            package: PackageFile(package),
        },
    ) {
        request_id
    } else {
        0
    }
}

/// Asks to uninstall the package under a fresh id: the id, or 0 when refused.
fn uninstall(caller: Caller<'_, HostState>, package_ptr: u32, package_len: u32) -> u32 {
    request_package(
        caller,
        "host_store_uninstall",
        package_ptr,
        package_len,
        |request_id, package| StoreRequest::Uninstall {
            request_id,
            package,
        },
    )
}

/// Asks to update the packages the list names, one per line, under a fresh id:
/// the id, or 0 when refused. An empty list names every widget the user installed.
fn update(mut caller: Caller<'_, HostState>, list_ptr: u32, list_len: u32) -> u32 {
    const IMPORT: &str = "host_store_update";
    if !forbid_unload(&mut caller, IMPORT) {
        return 0;
    }
    if list_len > MAX_STORE_UPDATE_LIST_BYTES {
        return 0;
    }
    let Some(list) = read_string(&caller, list_ptr, list_len) else {
        return 0;
    };
    let Some(packages) = update_list(&list) else {
        return 0;
    };
    let state = caller.data_mut();
    if !state.tap_gate.spend() {
        tracing::warn!("{IMPORT} refused: not in answer to a tap");
        return 0;
    }
    let request_id = state.store_request_alloc.alloc();
    if send(
        state,
        StoreRequest::Update {
            request_id,
            packages,
        },
    ) {
        request_id
    } else {
        0
    }
}

/// The names `list` holds one per line, or `None` for an empty, overlong or NUL-holding one,
/// which a Wayland string cannot carry.
fn update_list(list: &str) -> Option<Vec<String>> {
    if list.is_empty() {
        return Some(Vec::new());
    }
    list.split('\n')
        .map(|package| {
            let fits = !package.is_empty()
                && u32::try_from(package.len())
                    .is_ok_and(|len| len <= MAX_STORE_PACKAGE_NAME_BYTES)
                && !package.contains('\0');
            fits.then(|| package.to_owned())
        })
        .collect()
}

fn request_package(
    mut caller: Caller<'_, HostState>,
    import: &'static str,
    package_ptr: u32,
    package_len: u32,
    request: impl FnOnce(u32, String) -> StoreRequest,
) -> u32 {
    if !forbid_unload(&mut caller, import) {
        return 0;
    }
    if package_len > MAX_STORE_PACKAGE_NAME_BYTES {
        return 0;
    }
    let Some(package) = read_string(&caller, package_ptr, package_len) else {
        return 0;
    };
    // The name travels to the compositor as a Wayland string, which cannot hold a NUL.
    if package.contains('\0') {
        return 0;
    }
    let state = caller.data_mut();
    if !state.tap_gate.spend() {
        tracing::warn!("{import} refused: not in answer to a tap");
        return 0;
    }
    let request_id = state.store_request_alloc.alloc();
    if send(state, request(request_id, package)) {
        request_id
    } else {
        0
    }
}

/// Whether the host has a store with room to take the request.
fn send(state: &HostState, request: StoreRequest) -> bool {
    state
        .store_request_sender
        .as_ref()
        .is_some_and(|tx| tx.try_send(request).is_ok())
}
