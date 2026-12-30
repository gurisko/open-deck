//! `deck_widget_confirm_v1`: the prompt that lets the person at the device
//! allow or refuse a widget install or removal another widget asked for.

use std::time::{Duration, Instant};

use ::deck_widget_confirm_v1::server::deck_widget_confirm_v1::{self, DeckWidgetConfirmV1};
use bmc::compositor::{
    InstallAnswer, InstallConfirmAnswer, InstallOrigin, InstallPrompt, WidgetChange,
};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::state::CompositorState;
use super::wire_text::wire_text;

#[derive(Debug, Default)]
pub struct InstallConfirmState {
    resources: Vec<DeckWidgetConfirmV1>,
    /// The standing prompt, replayed to an overlay that binds while it stands.
    prompt: Option<StandingPrompt>,
    answers: Vec<InstallConfirmAnswer>,
}

#[derive(Debug)]
struct StandingPrompt {
    prompt: InstallPrompt,
    /// When the prompt counts as declined, so a replay offers only the time left.
    deadline: Instant,
}

impl InstallConfirmState {
    /// Show the prompt, asked at `now`, on every overlay.
    /// With no overlay to show it, the prompt is declined at once: nobody can allow it.
    /// An overlay bound below the version that carries the prompt's event cannot show it either.
    pub fn ask(&mut self, prompt: InstallPrompt, now: Instant) {
        self.resources.retain(Resource::is_alive);
        if !self
            .resources
            .iter()
            .any(|resource| shows(resource, &prompt.change))
        {
            tracing::warn!(
                prompt.request_id,
                "no install confirmation overlay; declining the prompt"
            );
            self.answers.push(InstallConfirmAnswer {
                request_id: prompt.request_id,
                answer: InstallAnswer::Decline,
            });
            return;
        }
        for resource in &self.resources {
            send_prompt(resource, &prompt, prompt.timeout);
        }
        self.prompt = Some(StandingPrompt {
            deadline: now + prompt.timeout,
            prompt,
        });
    }

    /// Take the prompt `request_id` off every overlay, unanswered.
    pub fn withdraw(&mut self, request_id: u32) {
        if self.end_prompt(request_id) {
            self.withdraw_from(request_id, None);
        }
    }

    pub fn drain_answers(&mut self) -> Vec<InstallConfirmAnswer> {
        std::mem::take(&mut self.answers)
    }

    fn answer(&mut self, from: &DeckWidgetConfirmV1, request_id: u32, answer: InstallAnswer) {
        if !self.end_prompt(request_id) {
            tracing::debug!(
                request_id,
                "ignored an answer to a prompt that no longer stands"
            );
            return;
        }
        self.answers
            .push(InstallConfirmAnswer { request_id, answer });
        self.withdraw_from(request_id, Some(from));
    }

    /// Whether `request_id` names the standing prompt, which it then clears.
    fn end_prompt(&mut self, request_id: u32) -> bool {
        let stands = self
            .prompt
            .as_ref()
            .is_some_and(|standing| standing.prompt.request_id == request_id);
        if stands {
            self.prompt = None;
        }
        stands
    }

    fn withdraw_from(&mut self, request_id: u32, except: Option<&DeckWidgetConfirmV1>) {
        self.resources.retain(Resource::is_alive);
        for resource in &self.resources {
            if Some(resource) != except {
                resource.install_withdrawn(request_id);
            }
        }
    }

    fn bind(&mut self, resource: DeckWidgetConfirmV1) {
        if let Some(standing) = &self.prompt {
            let left = standing.deadline.saturating_duration_since(Instant::now());
            send_prompt(&resource, &standing.prompt, left);
        }
        self.resources.push(resource);
    }
}

/// Whether `resource` is bound at a version that carries `change`'s event.
fn shows(resource: &DeckWidgetConfirmV1, change: &WidgetChange) -> bool {
    match change {
        WidgetChange::Install { .. } | WidgetChange::Uninstall { .. } => true,
        WidgetChange::Update { .. } => {
            resource.version() >= deck_widget_confirm_v1::EVT_UPDATE_REQUESTED_SINCE
        }
    }
}

fn send_prompt(resource: &DeckWidgetConfirmV1, prompt: &InstallPrompt, timeout: Duration) {
    if !shows(resource, &prompt.change) {
        return;
    }
    let name = wire_text(prompt.name.as_str());
    let requester = wire_text(prompt.requester.as_str());
    let offer_block = u32::from(prompt.offer_block);
    match &prompt.change {
        WidgetChange::Install { origin } => resource.install_requested(
            prompt.request_id,
            name,
            match origin {
                InstallOrigin::Catalogue => deck_widget_confirm_v1::Origin::Catalogue,
                InstallOrigin::PackageFile => deck_widget_confirm_v1::Origin::PackageFile,
            },
            requester,
            millis(timeout),
            millis(prompt.timeout),
            offer_block,
        ),
        WidgetChange::Uninstall { scenes } => resource.uninstall_requested(
            prompt.request_id,
            name,
            u32::try_from(*scenes).unwrap_or(u32::MAX),
            requester,
            millis(timeout),
            millis(prompt.timeout),
            offer_block,
        ),
        WidgetChange::Update { widgets } => resource.update_requested(
            prompt.request_id,
            name,
            u32::try_from(*widgets).unwrap_or(u32::MAX),
            requester,
            millis(timeout),
            millis(prompt.timeout),
            offer_block,
        ),
    }
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

impl GlobalDispatch<DeckWidgetConfirmV1, ()> for CompositorState {
    fn bind(
        state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<DeckWidgetConfirmV1>,
        (): &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let resource = data_init.init(resource, ());
        state.install_confirm.bind(resource);
    }
}

impl Dispatch<DeckWidgetConfirmV1, ()> for CompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &DeckWidgetConfirmV1,
        request: deck_widget_confirm_v1::Request,
        (): &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        let (request_id, answer) = match request {
            deck_widget_confirm_v1::Request::Accept { request_id } => {
                (request_id, InstallAnswer::Accept)
            }
            deck_widget_confirm_v1::Request::Decline { request_id } => {
                (request_id, InstallAnswer::Decline)
            }
            deck_widget_confirm_v1::Request::DeclineAndBlock { request_id } => {
                (request_id, InstallAnswer::DeclineAndBlock)
            }
            deck_widget_confirm_v1::Request::Destroy => {
                state.install_confirm.resources.retain(|r| r != resource);
                return;
            }
            other => {
                tracing::warn!("Unknown deck_widget_confirm_v1 request: {other:?}");
                return;
            }
        };
        state.install_confirm.answer(resource, request_id, answer);
    }
}

pub fn create_global(display: &DisplayHandle) {
    display.create_global::<CompositorState, DeckWidgetConfirmV1, ()>(
        DeckWidgetConfirmV1::interface().version,
        (),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn weather() -> InstallPrompt {
        InstallPrompt {
            request_id: 7,
            name: "Weather".to_owned(),
            change: WidgetChange::Install {
                origin: InstallOrigin::Catalogue,
            },
            requester: "App Store".to_owned(),
            timeout: Duration::from_secs(10),
            offer_block: false,
        }
    }

    #[test]
    fn a_prompt_with_no_overlay_to_show_it_is_declined() {
        let mut state = InstallConfirmState::default();

        state.ask(weather(), Instant::now());

        assert_eq!(
            state.drain_answers(),
            vec![InstallConfirmAnswer {
                request_id: 7,
                answer: InstallAnswer::Decline,
            }]
        );
    }

    #[test]
    fn an_answer_to_a_prompt_that_never_stood_is_ignored() {
        let mut state = InstallConfirmState::default();

        assert!(
            !state.end_prompt(7),
            "a stale or forged id must not reach bmc as an answer"
        );
    }

    #[test]
    fn a_withdrawn_prompt_takes_no_answer() {
        let mut state = InstallConfirmState {
            prompt: Some(StandingPrompt {
                prompt: weather(),
                deadline: Instant::now(),
            }),
            ..InstallConfirmState::default()
        };

        state.withdraw(7);

        assert!(!state.end_prompt(7));
    }
}

/// Drives a real in-process Wayland client/server handshake over a `UnixStream::pair()`,
/// so the prompt and the answer are checked as the overlay sends and sees them.
#[cfg(test)]
mod wire_test {
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use ::deck_widget_confirm_v1::client::deck_widget_confirm_v1::{self as client_api};
    use bmc::compositor::{
        InstallAnswer, InstallConfirmAnswer, InstallOrigin, InstallPrompt, WidgetChange,
    };
    use smithay::reexports::wayland_server::Display;
    use wayland_client::protocol::{wl_callback, wl_registry};
    use wayland_client::{Connection, Dispatch, EventQueue, Proxy as _, QueueHandle};

    use crate::compositor::state::{ClientState, CompositorState};

    /// The `install_requested` arguments these tests check.
    #[derive(Debug, PartialEq, Eq)]
    struct Requested {
        request_id: u32,
        requester: String,
        timeout_ms: u32,
        span_ms: u32,
        offer_block: u32,
    }

    /// The `uninstall_requested` arguments these tests check.
    #[derive(Debug, PartialEq, Eq)]
    struct UninstallRequested {
        request_id: u32,
        name: String,
        scenes: u32,
        timeout_ms: u32,
        span_ms: u32,
    }

    /// The `update_requested` arguments these tests check.
    #[derive(Debug, PartialEq, Eq)]
    struct UpdateRequested {
        request_id: u32,
        name: String,
        count: u32,
    }

    struct TestClient {
        /// The highest version the overlay binds at.
        understands: u32,
        confirm: Option<client_api::DeckWidgetConfirmV1>,
        requested: Vec<Requested>,
        uninstalls: Vec<UninstallRequested>,
        updates: Vec<UpdateRequested>,
    }

    impl Default for TestClient {
        fn default() -> Self {
            Self {
                understands: client_api::DeckWidgetConfirmV1::interface().version,
                confirm: None,
                requested: Vec::new(),
                uninstalls: Vec::new(),
                updates: Vec::new(),
            }
        }
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for TestClient {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            (): &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
                && interface == "deck_widget_confirm_v1"
            {
                state.confirm = Some(registry.bind::<client_api::DeckWidgetConfirmV1, _, _>(
                    name,
                    version.min(state.understands),
                    qh,
                    (),
                ));
            }
        }
    }

    impl Dispatch<wl_callback::WlCallback, ()> for TestClient {
        fn event(
            _: &mut Self,
            _: &wl_callback::WlCallback,
            _: wl_callback::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<client_api::DeckWidgetConfirmV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _: &client_api::DeckWidgetConfirmV1,
            event: client_api::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                client_api::Event::InstallRequested {
                    request_id,
                    requester,
                    timeout_ms,
                    span_ms,
                    offer_block,
                    ..
                } => state.requested.push(Requested {
                    request_id,
                    requester,
                    timeout_ms,
                    span_ms,
                    offer_block,
                }),
                client_api::Event::UninstallRequested {
                    request_id,
                    name,
                    scenes,
                    timeout_ms,
                    span_ms,
                    ..
                } => state.uninstalls.push(UninstallRequested {
                    request_id,
                    name,
                    scenes,
                    timeout_ms,
                    span_ms,
                }),
                client_api::Event::UpdateRequested {
                    request_id,
                    name,
                    count,
                    ..
                } => state.updates.push(UpdateRequested {
                    request_id,
                    name,
                    count,
                }),
                client_api::Event::InstallWithdrawn { .. } => {}
                other => panic!("BUG: unexpected event {other:?}"),
            }
        }
    }

    struct Bound {
        conn: Connection,
        queue: EventQueue<TestClient>,
        client: TestClient,
    }

    impl Bound {
        fn confirm(&self) -> &client_api::DeckWidgetConfirmV1 {
            self.client
                .confirm
                .as_ref()
                .expect("BUG: bind leaves the interface bound")
        }

        fn round(
            &mut self,
            display: &mut Display<CompositorState>,
            compositor: &mut CompositorState,
        ) {
            // The sync's `done` gives the round traffic even when the server has nothing to say.
            self.conn.display().sync(&self.queue.handle(), ());
            pump(display, compositor, self);
        }
    }

    fn compositor() -> (Display<CompositorState>, CompositorState) {
        let display: Display<CompositorState> =
            Display::new().expect("BUG: test Wayland display should initialize");
        let compositor = CompositorState::new(
            &display,
            480,
            1280,
            480,
            1280,
            60_000,
            "test-seat",
            &bmc_platform::HardwareProfile::for_product(bmc_platform::Product::Bmc100),
        );
        (display, compositor)
    }

    fn bind(display: &mut Display<CompositorState>, compositor: &mut CompositorState) -> Bound {
        bind_at(display, compositor, TestClient::default().understands)
    }

    fn bind_at(
        display: &mut Display<CompositorState>,
        compositor: &mut CompositorState,
        understands: u32,
    ) -> Bound {
        let (server_stream, client_stream) =
            UnixStream::pair().expect("BUG: unix socket pair should be creatable");
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("BUG: test client stream should be insertable into a fresh display");
        let conn = Connection::from_socket(client_stream)
            .expect("BUG: test client socket should form a valid connection");
        let queue: EventQueue<TestClient> = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ());
        let mut bound = Bound {
            conn,
            queue,
            client: TestClient {
                understands,
                ..TestClient::default()
            },
        };
        pump(display, compositor, &mut bound);
        assert!(
            bound.client.confirm.is_some(),
            "BUG: deck_widget_confirm_v1 global should have been advertised"
        );
        bound.round(display, compositor);
        bound
    }

    fn pump(
        display: &mut Display<CompositorState>,
        compositor: &mut CompositorState,
        bound: &mut Bound,
    ) {
        bound
            .conn
            .flush()
            .expect("BUG: test client flush should succeed on a live socket pair");
        display
            .dispatch_clients(compositor)
            .expect("BUG: test server dispatch should succeed on a live socket pair");
        display
            .flush_clients()
            .expect("BUG: test server flush should succeed on a live socket pair");
        bound
            .queue
            .blocking_dispatch(&mut bound.client)
            .expect("BUG: test client dispatch should succeed once the server has replied");
    }

    fn weather() -> InstallPrompt {
        InstallPrompt {
            request_id: 7,
            name: "Weather".to_owned(),
            change: WidgetChange::Install {
                origin: InstallOrigin::Catalogue,
            },
            requester: "App Store".to_owned(),
            timeout: Duration::from_secs(10),
            offer_block: true,
        }
    }

    fn remove_weather() -> InstallPrompt {
        InstallPrompt {
            change: WidgetChange::Uninstall { scenes: 2 },
            ..weather()
        }
    }

    fn update_widgets(widgets: usize) -> InstallPrompt {
        InstallPrompt {
            name: String::new(),
            change: WidgetChange::Update { widgets },
            ..weather()
        }
    }

    #[test]
    fn an_update_prompt_is_sent_as_update_requested() {
        let (mut display, mut compositor) = compositor();
        let mut overlay = bind(&mut display, &mut compositor);

        compositor
            .install_confirm
            .ask(update_widgets(3), Instant::now());
        overlay.round(&mut display, &mut compositor);

        assert_eq!(
            overlay.client.updates,
            vec![UpdateRequested {
                request_id: 7,
                name: String::new(),
                count: 3,
            }]
        );
    }

    #[test]
    fn an_overlay_that_predates_updates_declines_an_update_prompt() {
        let (mut display, mut compositor) = compositor();
        let mut overlay = bind_at(&mut display, &mut compositor, 1);

        compositor
            .install_confirm
            .ask(update_widgets(1), Instant::now());
        overlay.round(&mut display, &mut compositor);

        assert_eq!(
            (
                overlay.client.updates.len(),
                compositor.install_confirm.drain_answers()
            ),
            (
                0,
                vec![InstallConfirmAnswer {
                    request_id: 7,
                    answer: InstallAnswer::Decline,
                }]
            ),
            "nobody could allow a prompt no overlay shows"
        );
    }

    #[test]
    fn an_uninstall_prompt_is_sent_as_uninstall_requested() {
        let (mut display, mut compositor) = compositor();
        let mut overlay = bind(&mut display, &mut compositor);

        compositor
            .install_confirm
            .ask(remove_weather(), Instant::now());
        overlay.round(&mut display, &mut compositor);

        assert_eq!(
            (overlay.client.requested.len(), overlay.client.uninstalls),
            (
                0,
                vec![UninstallRequested {
                    request_id: 7,
                    name: "Weather".to_owned(),
                    scenes: 2,
                    timeout_ms: 10_000,
                    span_ms: 10_000,
                }]
            )
        );
    }

    #[test]
    fn a_late_overlay_is_replayed_an_uninstall_prompt() {
        let (mut display, mut compositor) = compositor();
        let _first = bind(&mut display, &mut compositor);
        let asked = Instant::now()
            .checked_sub(Duration::from_secs(6))
            .expect("BUG: the monotonic clock has run for longer than six seconds");
        compositor.install_confirm.ask(remove_weather(), asked);

        let late = bind(&mut display, &mut compositor);

        let ([], [replayed]) = (
            late.client.requested.as_slice(),
            late.client.uninstalls.as_slice(),
        ) else {
            panic!(
                "BUG: one standing uninstall prompt replays once as itself: {:?} {:?}",
                late.client.uninstalls, late.client.requested
            );
        };
        assert!(
            (3_000..=4_000).contains(&replayed.timeout_ms) && replayed.span_ms == 10_000,
            "six of the ten seconds are gone, the span is whole: {replayed:?}"
        );
    }

    #[test]
    fn a_decline_and_block_reaches_bmc_as_one() {
        let (mut display, mut compositor) = compositor();
        let mut overlay = bind(&mut display, &mut compositor);
        compositor.install_confirm.ask(weather(), Instant::now());

        overlay.confirm().decline_and_block(7);
        overlay.round(&mut display, &mut compositor);

        assert_eq!(
            compositor.install_confirm.drain_answers(),
            vec![InstallConfirmAnswer {
                request_id: 7,
                answer: InstallAnswer::DeclineAndBlock,
            }]
        );
    }

    #[test]
    fn a_late_overlay_is_given_only_the_time_left() {
        let (mut display, mut compositor) = compositor();
        let _first = bind(&mut display, &mut compositor);
        let asked = Instant::now()
            .checked_sub(Duration::from_secs(6))
            .expect("BUG: the monotonic clock has run for longer than six seconds");
        compositor.install_confirm.ask(weather(), asked);

        let late = bind(&mut display, &mut compositor);

        let [requested] = late.client.requested.as_slice() else {
            panic!(
                "BUG: one standing prompt replays once: {:?}",
                late.client.requested
            );
        };
        assert!(
            (3_000..=4_000).contains(&requested.timeout_ms),
            "six of the ten seconds are gone: {requested:?}"
        );
    }

    #[test]
    fn a_late_overlay_is_given_the_whole_span() {
        let (mut display, mut compositor) = compositor();
        let _first = bind(&mut display, &mut compositor);
        let asked = Instant::now()
            .checked_sub(Duration::from_secs(6))
            .expect("BUG: the monotonic clock has run for longer than six seconds");
        compositor.install_confirm.ask(weather(), asked);

        let late = bind(&mut display, &mut compositor);

        let spans: Vec<u32> = late
            .client
            .requested
            .iter()
            .map(|requested| requested.span_ms)
            .collect();
        assert_eq!(spans, [10_000], "the fill starts part of the way along");
    }

    #[test]
    fn a_prompt_carries_who_asks_and_the_offer_to_block() {
        let (mut display, mut compositor) = compositor();
        let mut overlay = bind(&mut display, &mut compositor);

        compositor.install_confirm.ask(weather(), Instant::now());
        overlay.round(&mut display, &mut compositor);

        assert_eq!(
            overlay.client.requested,
            vec![Requested {
                request_id: 7,
                requester: "App Store".to_owned(),
                timeout_ms: 10_000,
                span_ms: 10_000,
                offer_block: 1,
            }]
        );
    }
}
