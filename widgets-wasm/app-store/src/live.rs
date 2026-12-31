//! The entry points the host calls: the catalogue and the requests' statuses come in
//! as system deliveries, the screenshots over HTTP, and each frame folds the touches in.

use std::time::Duration;

use bmc_forge_ui::Theme;
use bmc_forge_ui::framed_screen::FramedScreen;
use bmc_forge_ui::keyboard::layout::QWERTY_US;
use bmc_forge_ui::keyboard::sound::SilentSink;
use bmc_forge_ui::keyboard::{
    KeySet, KeyboardIcons, KeyboardInput, KeyboardResult, KeyboardState, KeyboardTheme,
    KeyboardTree,
};
use bmc_forge_ui::motion::{Axis, Pan, PanEvent, Scroll, Spin, Stops};
use bmc_forge_ui::shelf::ShelfCard;
use bmc_wasm_sdk::assets::ensure_registered;
use bmc_wasm_sdk::picture::{Picture, PictureOutcome};
use bmc_wasm_sdk::store::{InstallableWidget, WidgetInstallStatus};
use bmc_wasm_sdk::{
    BitmapId, Building, Fetch, FetchRequest, FetchResponse, Fit, ImageJobId, Intl, Svg, TextStyle,
    TreeRenderResult, Widget, format_message, include_svg, kv, render_ui, request_frame,
    request_frame_after, store, system, widget,
};

use crate::catalogue::{self, Action, Arranged, SearchIndex};
use crate::view::{
    self, ACTION_KEY, BACK_KEY, CARD, DISCOVER_KEY, INSTALLED_KEY, Icons, Listing, Pending,
    QUERY_KEY, RETRY_KEY, SCROLL_KEY, SEARCH_KEY, SHOTS_KEY, Screen, Store, Tab, UPDATE_ALL_KEY,
    UPDATES_KEY,
};

const MAGNIFY: Svg = include_svg!("assets/magnify.svg");
/// The last catalogue the store reached, as the host sent it.
const KEPT_CATALOGUE: &str = "catalogue";
const NOTICE_FOR: Duration = Duration::from_secs(5);
/// The pictures kept decoded at once: a screenful of cards and a page's screenshot, with room to spare.
const PICTURES_KEPT: usize = 24;
/// A text's width the keyboard's field lays its cursor by, from its length:
/// a widget cannot measure text, and a typical glyph is about this share of the type size.
const GLYPH_WIDTH_SHARE: f32 = 0.55;

/// A request the store made, until its last status.
struct Request {
    id: u32,
    kind: RequestKind,
    /// The widget's name, empty for an update of every widget.
    name: String,
    /// The widget's package, `None` for an update of every widget.
    package: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestKind {
    Install,
    Update,
    Remove,
}

enum Picturing {
    /// Dropping the fetch cancels it.
    Fetching(Fetch),
    Decoding(ImageJobId),
    /// Held back while the content moves: drawing a picture first uploads it.
    Decoded(Picture),
    Shown(Picture),
    Failed,
}

/// A picture by its URL, and the frame that last wanted it.
struct Kept {
    url: String,
    fit: Fit,
    state: Option<Picturing>,
    wanted: u64,
}

/// The screenshots, fetched and decoded one at a time: the host runs one decode at a time.
#[derive(Default)]
struct Pictures {
    kept: Vec<Kept>,
    frame: u64,
}

impl Pictures {
    fn shown(&self, url: &str) -> Option<BitmapId> {
        self.kept
            .iter()
            .find(|kept| kept.url == url)
            .and_then(|kept| match &kept.state {
                Some(Picturing::Shown(picture)) => picture.id(),
                _ => None,
            })
    }

    fn want(&mut self, url: &str, fit: Fit) {
        if url.is_empty() {
            return;
        }
        let frame = self.frame;
        if let Some(kept) = self.kept.iter_mut().find(|kept| kept.url == url) {
            kept.wanted = frame;
            // A picture the host released while the widget slept is fetched again.
            if matches!(&kept.state, Some(Picturing::Shown(picture)) if picture.id().is_none()) {
                kept.state = None;
            }
            return;
        }
        self.kept.push(Kept {
            url: url.to_owned(),
            fit,
            state: None,
            wanted: frame,
        });
        if self.kept.len() > PICTURES_KEPT
            && let Some(oldest) = self
                .kept
                .iter()
                .enumerate()
                .filter(|(_, kept)| {
                    kept.state.as_ref().is_none_or(|state| {
                        !matches!(state, Picturing::Fetching(_) | Picturing::Decoding(_))
                    })
                })
                .min_by_key(|(_, kept)| kept.wanted)
                .map(|(at, _)| at)
        {
            self.kept.remove(oldest);
        }
    }

    /// Lets the pictures decoded while the content moved be drawn.
    fn reveal(&mut self) {
        for kept in &mut self.kept {
            kept.state = match kept.state.take() {
                Some(Picturing::Decoded(picture)) => Some(Picturing::Shown(picture)),
                other => other,
            };
        }
    }

    fn retry_failed(&mut self) {
        for kept in &mut self.kept {
            if matches!(kept.state, Some(Picturing::Failed)) {
                kept.state = None;
            }
        }
    }

    fn busy(&self) -> bool {
        self.kept.iter().any(|kept| {
            matches!(
                kept.state,
                Some(Picturing::Fetching(_) | Picturing::Decoding(_))
            )
        })
    }

    /// The newest picture wanted that nothing has started on.
    fn next(&self) -> Option<usize> {
        self.kept
            .iter()
            .enumerate()
            .filter(|(_, kept)| kept.state.is_none())
            .max_by_key(|(_, kept)| kept.wanted)
            .map(|(at, _)| at)
    }
}

struct AppStore {
    intl: Intl,
    theme: Theme,
    icons: Icons,
    keyboard_icons: KeyboardIcons,
    /// Registering an icon needs the renderer, which only a frame has.
    icons_registered: bool,
    /// The time the frames have added up to: a widget has no clock.
    now: Duration,
    screen: Screen,
    /// The screens back leads to.
    history: Vec<Screen>,
    widgets: Vec<InstallableWidget>,
    /// `widgets` laid out as the screens show them, kept in step with it.
    arranged: Arranged,
    listing: ListingState,
    /// The catalogue as the host last sent it, to tell a new answer from the same one.
    answer: Option<String>,
    asked: bool,
    scroll: Scroll,
    shelves: Vec<Scroll>,
    pan: Pan,
    /// The Discover shelf a finger came down on, which a sideways drag moves.
    panned_shelf: Option<usize>,
    shots_pan: Pan,
    shot: usize,
    pictures: Pictures,
    request: Option<Request>,
    spin: Spin,
    notice: Option<(String, Duration)>,
    query: String,
    search_index: SearchIndex,
    /// What the query finds, kept until the query or the catalogue changes.
    found: Vec<usize>,
    keyboard: KeyboardState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListingState {
    Loading,
    Unreachable,
    Live,
    Kept,
}

#[widget]
impl Widget for AppStore {
    fn init(_: &Building<Self>) -> Self {
        let intl = crate::intl();
        let keyboard = view::search_keyboard(&intl, "");
        Self {
            intl,
            theme: Theme::default(),
            icons: Icons {
                back: None,
                search: None,
            },
            keyboard_icons: KeyboardIcons::register(|_| None),
            icons_registered: false,
            now: Duration::ZERO,
            screen: Screen::Tab(Tab::Discover),
            history: Vec::new(),
            widgets: Vec::new(),
            arranged: Arranged::default(),
            listing: ListingState::Loading,
            answer: None,
            asked: false,
            scroll: Scroll::new(0.0, Stops::Free),
            shelves: Vec::new(),
            pan: Pan::default(),
            panned_shelf: None,
            shots_pan: Pan::default(),
            shot: 0,
            pictures: Pictures::default(),
            request: None,
            spin: Spin::new(Duration::ZERO),
            notice: None,
            query: String::new(),
            search_index: SearchIndex::new(&[], str::to_owned),
            found: Vec::new(),
            keyboard,
        }
    }

    fn render(&mut self, delta_ms: u32) {
        self.now += Duration::from_millis(u64::from(delta_ms));
        if !self.icons_registered {
            self.register_icons();
        }
        if !self.asked {
            self.ask_for_the_catalogue();
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, until)| *until <= self.now)
        {
            self.notice = None;
        }
        // A picture uploads in the frame that first draws it, which stutters a fling.
        if !self.content_moving() {
            self.pictures.reveal();
            self.pictures.frame += 1;
            self.want_pictures();
            self.fetch_next_picture();
        }

        let keyboard =
            matches!(self.screen, Screen::Search { typing: true }).then(|| self.keyboard_tree());
        let root = self.store(
            keyboard
                .as_ref()
                .map(|tree| tree.build(&self.keyboard, None)),
        );
        let result = render_ui(px(view::WIDTH), px(view::HEIGHT), root);
        let changed = self.act(&result, keyboard.as_ref(), delta_ms);

        if changed || self.moving() {
            request_frame();
        } else if let Some((_, until)) = &self.notice {
            request_frame_after(
                u32::try_from(until.saturating_sub(self.now).as_millis()).unwrap_or(u32::MAX),
            );
        }
    }

    fn on_system_update(&mut self) {
        self.take_catalogue();
        self.take_status();
        request_frame();
    }

    fn on_touch(&mut self) {
        request_frame();
    }

    /// The host releases the pictures while the widget sleeps; they are fetched again when wanted.
    fn on_sleep(&mut self) {
        self.pictures
            .kept
            .retain(|kept| matches!(kept.state, Some(Picturing::Decoding(_))));
    }

    fn on_wake(&mut self) {
        request_frame();
    }
}

impl AppStore {
    fn register_icons(&mut self) {
        self.icons = Icons {
            back: ensure_registered(&bmc_forge_ui::icons::ARROW_LEFT),
            search: ensure_registered(&MAGNIFY),
        };
        self.keyboard_icons = KeyboardIcons::register(ensure_registered);
        self.icons_registered = true;
    }

    fn store(&self, keyboard: Option<bmc_wasm_sdk::Node>) -> bmc_wasm_sdk::Node {
        let shelves: Vec<f32> = self
            .shelves
            .iter()
            .map(|shelf| shelf.offset(self.now))
            .collect();
        let image = |url: &str| self.pictures.shown(url);
        let pending = self.request.as_ref().map(|request| Pending {
            package: request.package.as_deref(),
            turn: self.spin.turn(self.now),
        });
        Store {
            intl: &self.intl,
            theme: &self.theme,
            listing: self.listing(),
            screen: &self.screen,
            icons: self.icons,
            scroll: self.scroll.offset(self.now),
            scrolling: self.scroll.held() || self.scroll.moving(self.now),
            shelves: &shelves,
            shot: self.shot,
            image: &image,
            pending,
            can_close: store::raised(),
            notice: self.notice.as_ref().map(|(words, _)| words.as_str()),
            query: &self.query,
            found: &self.found,
            arranged: &self.arranged,
            keyboard,
        }
        .view()
    }

    fn listing(&self) -> Listing<'_> {
        match self.listing {
            ListingState::Loading => Listing::Loading,
            ListingState::Unreachable => Listing::Unreachable,
            ListingState::Live | ListingState::Kept => Listing::Catalogue {
                widgets: &self.widgets,
                stale: self.listing == ListingState::Kept,
            },
        }
    }

    fn moving(&self) -> bool {
        self.request.is_some()
            || self.content_moving()
            || matches!(self.screen, Screen::Search { typing: true })
    }

    /// Whether a finger holds the content or it still glides.
    fn content_moving(&self) -> bool {
        self.scroll.moving(self.now)
            || self.shelves.iter().any(|shelf| shelf.moving(self.now))
            || self.pan.down_at().is_some()
            || self.shots_pan.down_at().is_some()
    }

    fn ask_for_the_catalogue(&mut self) {
        self.asked = true;
        if !store::request_list() {
            self.listing = ListingState::Unreachable;
        }
    }

    /// Takes a new catalogue: the one the host reached and keeps a copy of it,
    /// or the copy kept from before, brought up to what is installed now, when it could not.
    fn take_catalogue(&mut self) {
        let snapshot = system::current();
        let Some(json) = snapshot.installable_widgets() else {
            return;
        };
        if self.answer.as_deref() == Some(json) {
            return;
        }
        self.answer = Some(json.to_owned());
        let widgets = store::parse_installable(json);
        if catalogue::reached(&widgets) {
            if catalogue::worth_keeping(json) {
                kv::set(KEPT_CATALOGUE, json.as_bytes());
            } else {
                // An older copy would bring back what this catalogue no longer lists.
                kv::delete(KEPT_CATALOGUE);
            }
            self.widgets = widgets;
            self.listing = ListingState::Live;
        } else if let Some(kept) = kv::get_string(KEPT_CATALOGUE) {
            self.widgets = catalogue::with_installed_now(store::parse_installable(&kept), &widgets);
            self.listing = ListingState::Kept;
        } else {
            self.widgets = widgets;
            self.listing = ListingState::Unreachable;
        }
        self.arranged = Arranged::of(&self.widgets);
        self.index_the_catalogue();
        self.pictures.retry_failed();
        self.fit_scrolls();
    }

    fn take_status(&mut self) {
        let Some(status) = store::latest_install() else {
            return;
        };
        let Some(request) = self
            .request
            .as_ref()
            .filter(|request| request.id == status.request_id)
        else {
            return;
        };
        if status.status == WidgetInstallStatus::Accepted {
            return;
        }
        let words = outcome(&self.intl, request, status.status);
        self.request = None;
        if let Some(words) = words {
            self.notice = Some((words, self.now + NOTICE_FOR));
        }
        // Whatever the request ended in, the installed versions may have moved.
        self.ask_for_the_catalogue();
    }

    /// Folds the new catalogue's search text and searches it again.
    fn index_the_catalogue(&mut self) {
        let intl = &self.intl;
        self.search_index = SearchIndex::new(&self.widgets, |slug| {
            view::words::category_title(intl, slug)
        });
        self.found = self.search_index.find(&self.query);
    }

    /// Bounds every scroll by the content of the screen showing.
    fn fit_scrolls(&mut self) {
        let now = self.now;
        let stale = self.listing == ListingState::Kept;
        let content = match &self.screen {
            Screen::Tab(Tab::Discover) => {
                view::discover_content_height(self.arranged.discover.len(), stale)
            }
            Screen::Tab(Tab::Installed) => view::list_content_height(self.arranged.installed.len()),
            Screen::Tab(Tab::Updates) => view::list_content_height(self.arranged.updates.len()),
            Screen::Search { .. } | Screen::Page { .. } => 0.0,
        };
        self.scroll
            .set_max((content - view::CONTENT_HEIGHT).max(0.0), now);
        let counts: Vec<usize> = match &self.screen {
            Screen::Search { .. } => vec![self.found.len()],
            _ => self
                .arranged
                .discover
                .iter()
                .map(|shelf| shelf.widgets.len())
                .collect(),
        };
        let card = match &self.screen {
            Screen::Search { typing } => view::results_card(*typing),
            _ => CARD,
        };
        // Every shelf on a screen steps by the one card size; a new screen starts its shelves afresh.
        let pitch = view::shelf_geometry(card, 0).pitch();
        self.shelves
            .resize_with(counts.len(), || Scroll::new(0.0, Stops::Every(pitch)));
        for (shelf, count) in self.shelves.iter_mut().zip(counts) {
            shelf.set_max(view::shelf_geometry(card, count).max_offset(), now);
        }
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.scroll = Scroll::new(0.0, Stops::Free);
        self.shelves.clear();
        self.pan = Pan::default();
        self.panned_shelf = None;
        self.fit_scrolls();
    }

    fn open(&mut self, screen: Screen) {
        self.history.push(self.screen.clone());
        self.shot = 0;
        self.go(screen);
    }

    fn back(&mut self) {
        match self.history.pop() {
            Some(screen) => self.go(screen),
            None => close(),
        }
    }

    /// Asks for the pictures the screen shows.
    fn want_pictures(&mut self) {
        let scroll = self.scroll.offset(self.now);
        let (card_w, card_h) = ShelfCard::picture_size(CARD.width, CARD.image_height);
        let card = Fit::Cover {
            w: px(card_w),
            h: px(card_h),
        };
        let (full_w, full_h) = FramedScreen::picture_size(view::SHOT_WIDTH, view::SHOT_HEIGHT);
        let full = Fit::Cover {
            w: px(full_w),
            h: px(full_h),
        };
        let urls: Vec<(String, Fit)> = match &self.screen {
            Screen::Page { package } => self
                .widgets
                .iter()
                .find(|widget| &widget.package == package)
                .and_then(|widget| {
                    let last = widget.screenshots.len().saturating_sub(1);
                    widget.screenshots.get(self.shot.min(last))
                })
                .map(|shot| (shot.full.clone(), full))
                .into_iter()
                .collect(),
            Screen::Tab(Tab::Discover) => {
                let shelves = &self.arranged.discover;
                let stale = self.listing == ListingState::Kept;
                view::visible_shelves(shelves.len(), stale, scroll)
                    .flat_map(|at| {
                        let spec = &shelves[at];
                        let geometry = view::shelf_geometry(CARD, spec.widgets.len());
                        geometry
                            .visible(self.shelf_offset(at))
                            .map(|card| spec.widgets[card])
                    })
                    .filter_map(|at| self.card_url(at))
                    .map(|url| (url, card))
                    .collect()
            }
            Screen::Tab(tab @ (Tab::Installed | Tab::Updates)) => {
                let rows = if *tab == Tab::Installed {
                    &self.arranged.installed
                } else {
                    &self.arranged.updates
                };
                view::visible_rows(rows.len(), scroll)
                    .filter_map(|row| self.card_url(rows[row]))
                    .map(|url| (url, card))
                    .collect()
            }
            Screen::Search { typing } => {
                let results = &self.found;
                let geometry = view::shelf_geometry(view::results_card(*typing), results.len());
                geometry
                    .visible(self.shelf_offset(0))
                    .filter_map(|at| self.card_url(results[at]))
                    .map(|url| (url, card))
                    .collect()
            }
        };
        for (url, fit) in &urls {
            self.pictures.want(url, *fit);
        }
    }

    fn shelf_offset(&self, at: usize) -> f32 {
        self.shelves
            .get(at)
            .map_or(0.0, |scroll| scroll.offset(self.now))
    }

    fn card_url(&self, at: usize) -> Option<String> {
        self.widgets[at]
            .screenshots
            .first()
            .map(|shot| shot.card.clone())
    }

    fn fetch_next_picture(&mut self) {
        if self.pictures.busy() {
            return;
        }
        let Some(at) = self.pictures.next() else {
            return;
        };
        let url = self.pictures.kept[at].url.clone();
        let state = match FetchRequest::get(&url)
            .host_body()
            .send_on(self, Self::on_picture_fetched)
        {
            Ok(fetch) => Picturing::Fetching(fetch),
            Err(_) => Picturing::Failed,
        };
        self.pictures.kept[at].state = Some(state);
    }

    fn on_picture_fetched(&mut self, response: &FetchResponse) {
        let Some(at) = self.pictures.kept.iter().position(|kept| {
            matches!(&kept.state, Some(Picturing::Fetching(fetch)) if fetch.id() == response.request_id)
        }) else {
            return;
        };
        let fit = self.pictures.kept[at].fit;
        let state = match response.body_ref().filter(|_| response.ok()) {
            Some(body) => match Picture::decode(self, body, fit, Self::on_picture_decoded) {
                Ok(job) => Picturing::Decoding(job),
                Err(_) => Picturing::Failed,
            },
            None => Picturing::Failed,
        };
        self.pictures.kept[at].state = Some(state);
        request_frame();
    }

    fn on_picture_decoded(&mut self, job: ImageJobId, outcome: PictureOutcome) {
        if let Some(kept) =
            self.pictures.kept.iter_mut().find(
                |kept| matches!(kept.state, Some(Picturing::Decoding(current)) if current == job),
            )
        {
            kept.state = match outcome {
                PictureOutcome::Ready(picture) => Some(Picturing::Decoded(picture)),
                PictureOutcome::Failed => Some(Picturing::Failed),
                PictureOutcome::WhileDormant => None,
            };
        }
        request_frame();
    }

    fn keyboard_tree(&self) -> KeyboardTree<'static> {
        KeyboardTree {
            layout: &QWERTY_US,
            key_set: KeySet::Full,
            theme: &KeyboardTheme::CARBON_DARK,
            icons: self.keyboard_icons,
            width: view::WIDTH,
            height: view::keyboard_height(),
        }
    }

    /// Folds a frame's touches in; whether anything changed that the next frame shows.
    fn act(
        &mut self,
        result: &TreeRenderResult,
        keyboard: Option<&KeyboardTree<'_>>,
        delta_ms: u32,
    ) -> bool {
        let clicked = |key: &str| result.clicks.contains_key(key);
        let mut changed = false;
        if let Some(keyboard) = keyboard {
            changed |= self.type_in(keyboard, result, delta_ms);
        }
        for (key, tab) in [
            (DISCOVER_KEY, Tab::Discover),
            (INSTALLED_KEY, Tab::Installed),
            (UPDATES_KEY, Tab::Updates),
        ] {
            if clicked(key) {
                self.history.clear();
                self.go(Screen::Tab(tab));
                return true;
            }
        }
        if clicked(SEARCH_KEY) {
            self.keyboard = view::search_keyboard(&self.intl, &self.query);
            self.open(Screen::Search { typing: true });
            return true;
        }
        if clicked(BACK_KEY) {
            self.back();
            return true;
        }
        if clicked(QUERY_KEY) {
            self.keyboard = view::search_keyboard(&self.intl, &self.query);
            self.go(Screen::Search { typing: true });
            return true;
        }
        if clicked(RETRY_KEY) {
            self.pictures.retry_failed();
            self.listing = ListingState::Loading;
            self.answer = None;
            self.ask_for_the_catalogue();
            return true;
        }
        if clicked(UPDATE_ALL_KEY) && self.request.is_none() {
            self.ask(RequestKind::Update, None);
            return true;
        }
        if clicked(ACTION_KEY)
            && self.request.is_none()
            && let Screen::Page { package } = &self.screen
            && let Some(at) = self
                .widgets
                .iter()
                .position(|widget| &widget.package == package)
        {
            self.act_on(at);
            return true;
        }
        changed |= self.swipe_shots(result);
        changed |= self.pan_content(result);
        changed
    }

    fn type_in(
        &mut self,
        keyboard: &KeyboardTree<'_>,
        result: &TreeRenderResult,
        delta_ms: u32,
    ) -> bool {
        let click = result
            .clicks
            .iter()
            .find(|(key, _)| !is_ours(key))
            .map(|(key, hit)| (key.as_str(), *hit));
        let held = result
            .drags
            .iter()
            .find(|(key, _)| !is_ours(key))
            .map(|(key, hit)| (key.as_str(), *hit));
        let mut widths = |style: &TextStyle, text: &str| estimated_width(style, text);
        let applied = keyboard.apply(
            &mut self.keyboard,
            KeyboardInput {
                click,
                held,
                strokes: &[],
            },
            delta_ms,
            &mut SilentSink,
            &mut widths,
        );
        let typed = self.keyboard.text() != self.query;
        if typed {
            self.query = self.keyboard.text().to_owned();
            self.found = self.search_index.find(&self.query);
            self.fit_scrolls();
        }
        match applied.result {
            KeyboardResult::Editing => applied.redraw || typed || click.is_some(),
            KeyboardResult::Confirmed(_) => {
                self.go(Screen::Search { typing: false });
                true
            }
            KeyboardResult::Cancelled => {
                self.back();
                true
            }
        }
    }

    fn swipe_shots(&mut self, result: &TreeRenderResult) -> bool {
        let finger = result.drags.get(SHOTS_KEY).map(|hit| (hit.x, hit.y));
        let Screen::Page { package } = &self.screen else {
            return false;
        };
        let count = self
            .widgets
            .iter()
            .find(|widget| &widget.package == package)
            .map_or(0, |widget| widget.screenshots.len());
        match self.shots_pan.frame(finger) {
            // Far enough sideways, the finger steps to the neighbouring screenshot.
            PanEvent::Drag {
                axis: Axis::Horizontal,
                by,
            } if by.abs() > 0.0 => {
                if let Some((down_x, _)) = self.shots_pan.down_at()
                    && let Some((x, _)) = finger
                {
                    let travelled = x - down_x;
                    if travelled < -view::SHOT_WIDTH / 6.0 && self.shot + 1 < count {
                        self.shot += 1;
                        self.shots_pan = Pan::default();
                    } else if travelled > view::SHOT_WIDTH / 6.0 && self.shot > 0 {
                        self.shot -= 1;
                        self.shots_pan = Pan::default();
                    }
                }
                true
            }
            PanEvent::Idle | PanEvent::Resting => false,
            PanEvent::Down { .. }
            | PanEvent::Drag { .. }
            | PanEvent::Tap { .. }
            | PanEvent::Lift { .. } => true,
        }
    }

    fn pan_content(&mut self, result: &TreeRenderResult) -> bool {
        let finger = result.drags.get(SCROLL_KEY).map(|hit| (hit.x, hit.y));
        let now = self.now;
        match self.pan.frame(finger) {
            PanEvent::Idle | PanEvent::Resting => false,
            PanEvent::Down { at } => {
                self.scroll.press(now);
                self.panned_shelf = self.shelf_at(at);
                if let Some(shelf) = self.panned_shelf.and_then(|at| self.shelves.get_mut(at)) {
                    shelf.press(now);
                }
                true
            }
            PanEvent::Drag {
                axis: Axis::Vertical,
                by,
            } => {
                self.scroll.drag(by, now);
                true
            }
            PanEvent::Drag {
                axis: Axis::Horizontal,
                by,
            } => {
                if let Some(shelf) = self.panned_shelf.and_then(|at| self.shelves.get_mut(at)) {
                    shelf.drag(by, now);
                }
                true
            }
            PanEvent::Lift { .. } => {
                self.scroll.release(now);
                if let Some(shelf) = self
                    .panned_shelf
                    .take()
                    .and_then(|at| self.shelves.get_mut(at))
                {
                    shelf.release(now);
                }
                true
            }
            PanEvent::Tap { at } => {
                self.scroll.release(now);
                if let Some(shelf) = self
                    .panned_shelf
                    .take()
                    .and_then(|at| self.shelves.get_mut(at))
                {
                    shelf.release(now);
                }
                self.tap(at);
                true
            }
        }
    }

    /// The shelf a finger came down on, at a point of the content's touch area.
    fn shelf_at(&self, at: (f32, f32)) -> Option<usize> {
        match &self.screen {
            Screen::Tab(Tab::Discover) => {
                let point = (at.0, at.1 + self.scroll.offset(self.now));
                view::shelf_under(
                    point,
                    self.arranged.discover.len(),
                    self.listing == ListingState::Kept,
                )
                .map(|(shelf, _)| shelf)
            }
            Screen::Search { .. } => Some(0),
            Screen::Tab(Tab::Installed | Tab::Updates) | Screen::Page { .. } => None,
        }
    }

    fn tap(&mut self, at: (f32, f32)) {
        let now = self.now;
        let point = (at.0, at.1 + self.scroll.offset(now));
        match self.screen.clone() {
            Screen::Tab(Tab::Discover) => {
                let shelves = &self.arranged.discover;
                let card_height = ShelfCard::height(CARD.image_height);
                let Some((tapped, on_cards)) =
                    view::shelf_under(point, shelves.len(), self.listing == ListingState::Kept)
                else {
                    return;
                };
                let offset = self
                    .shelves
                    .get(tapped)
                    .map_or(0.0, |scroll| scroll.offset(now));
                let geometry = view::shelf_geometry(CARD, shelves[tapped].widgets.len());
                if on_cards.1 >= 0.0
                    && let Some((card, _)) = geometry.card_hit(on_cards, offset, card_height)
                {
                    let package = self.widgets[shelves[tapped].widgets[card]].package.clone();
                    self.open(Screen::Page { package });
                }
            }
            Screen::Search { typing } => {
                let card = view::results_card(typing);
                let results = &self.found;
                let offset = self
                    .shelves
                    .first()
                    .map_or(0.0, |scroll| scroll.offset(now));
                let geometry = view::shelf_geometry(card, results.len());
                let card_height = ShelfCard::height(card.image_height);
                let header = bmc_forge_ui::shelf::Shelf::height(card_height) - card_height;
                if let Some((hit, _)) =
                    geometry.card_hit((at.0, at.1 - header), offset, card_height)
                    && at.1 >= header
                {
                    let package = self.widgets[results[hit]].package.clone();
                    self.open(Screen::Page { package });
                }
            }
            Screen::Tab(tab @ (Tab::Installed | Tab::Updates)) => {
                let rows = if tab == Tab::Installed {
                    &self.arranged.installed
                } else {
                    &self.arranged.updates
                };
                let Some(hit) = view::list_hit(point, rows.len()) else {
                    return;
                };
                let at = rows[hit.row];
                if hit.on_button {
                    if self.request.is_none()
                        && catalogue::action(&self.widgets[at]) != Action::None
                    {
                        if tab == Tab::Updates {
                            self.ask(RequestKind::Update, Some(at));
                        } else {
                            self.ask(RequestKind::Remove, Some(at));
                        }
                    }
                } else if catalogue::reached(std::slice::from_ref(&self.widgets[at])) {
                    let package = self.widgets[at].package.clone();
                    self.open(Screen::Page { package });
                }
            }
            Screen::Page { .. } => {}
        }
    }

    fn act_on(&mut self, at: usize) {
        match catalogue::action(&self.widgets[at]) {
            Action::Install => self.ask(RequestKind::Install, Some(at)),
            Action::Update => self.ask(RequestKind::Update, Some(at)),
            Action::Remove => self.ask(RequestKind::Remove, Some(at)),
            Action::None => {}
        }
    }

    /// Makes a request in answer to this frame's tap, for the widget at `at`, every widget when `None`.
    fn ask(&mut self, kind: RequestKind, at: Option<usize>) {
        let widget = at.map(|at| &self.widgets[at]);
        let package = widget.map(|widget| widget.package.clone());
        let id = match (kind, package.as_deref()) {
            (RequestKind::Install, Some(package)) => store::install(package),
            (RequestKind::Remove, Some(package)) => store::uninstall(package),
            (RequestKind::Update, Some(package)) => store::update(&[package]),
            (RequestKind::Update, None) => store::update(&[]),
            (RequestKind::Install | RequestKind::Remove, None) => None,
        };
        let name = widget.map(|widget| widget.name.clone()).unwrap_or_default();
        if let Some(id) = id {
            self.spin = Spin::new(self.now);
            self.request = Some(Request {
                id,
                kind,
                name,
                package,
            });
        } else {
            let intl = &self.intl;
            let words = format_message!(
                intl,
                default_message: "The Deck didn't take the request. Tap again.",
                description: "App Store, a notice at the bottom of the screen when a tap on Install, Update or Remove could not be passed on to the Deck",
            );
            self.notice = Some((words, self.now + NOTICE_FOR));
        }
    }
}

/// A whole, positive size in logical pixels, as the host takes it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the screen's and the pictures' sizes are whole, positive pixels"
)]
fn px(size: f32) -> u32 {
    size as u32
}

/// Whether a touch key is one of the store's own, rather than the keyboard's.
fn is_ours(key: &str) -> bool {
    [
        DISCOVER_KEY,
        INSTALLED_KEY,
        UPDATES_KEY,
        SEARCH_KEY,
        BACK_KEY,
        RETRY_KEY,
        UPDATE_ALL_KEY,
        SCROLL_KEY,
        SHOTS_KEY,
        ACTION_KEY,
        QUERY_KEY,
    ]
    .contains(&key)
        || key.starts_with("shelf-")
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a search is a few dozen characters, and type sizes are small"
)]
fn estimated_width(style: &TextStyle, text: &str) -> f32 {
    text.chars().count() as f32 * style.size as f32 * GLYPH_WIDTH_SHARE
}

/// How a request ended, as the notice says it; `None` when the user said no, which needs no word.
fn outcome(intl: &Intl, request: &Request, status: WidgetInstallStatus) -> Option<String> {
    let name = request.name.as_str();
    Some(match (status, request.kind) {
        (WidgetInstallStatus::Declined | WidgetInstallStatus::Accepted, _) => return None,
        (WidgetInstallStatus::Succeeded, RequestKind::Install) => format_message!(
            intl,
            default_message: "{name} is installed and has a scene of its own.",
            description: "App Store, a notice at the bottom of the screen once a widget installed; the Deck places it in a new scene; name is the widget's name",
            values: { name: name },
        ),
        (WidgetInstallStatus::Succeeded, RequestKind::Remove) => format_message!(
            intl,
            default_message: "{name} is removed.",
            description: "App Store, a notice at the bottom of the screen once a widget was uninstalled; name is the widget's name",
            values: { name: name },
        ),
        (WidgetInstallStatus::Succeeded, RequestKind::Update) if request.package.is_some() => {
            format_message!(
                intl,
                default_message: "{name} is up to date.",
                description: "App Store, a notice at the bottom of the screen once a widget updated to its newest version; name is the widget's name",
                values: { name: name },
            )
        }
        (WidgetInstallStatus::Succeeded, RequestKind::Update) => format_message!(
            intl,
            default_message: "Your widgets are up to date.",
            description: "App Store, a notice at the bottom of the screen once Update all updated every widget",
        ),
        (WidgetInstallStatus::Busy, _) => format_message!(
            intl,
            default_message: "The Deck is busy with another change. Try again in a moment.",
            description: "App Store, a notice at the bottom of the screen when an install, update or removal could not start because another one, or a firmware update, is running",
        ),
        (WidgetInstallStatus::Blocked, _) => format_message!(
            intl,
            default_message: "You blocked the store from asking for an hour.",
            description: "App Store, a notice at the bottom of the screen when the user chose, on the Deck's prompt, to stop the store asking to install or remove widgets; the block ends after an hour or a restart",
        ),
        (WidgetInstallStatus::NeedsFirmware, _) => format_message!(
            intl,
            default_message: "This needs a newer firmware. Update the Deck first.",
            description: "App Store, a notice at the bottom of the screen when a widget or its update needs a newer Deck firmware than the one installed",
        ),
        (WidgetInstallStatus::Unavailable, RequestKind::Install) => format_message!(
            intl,
            default_message: "{name} can't be installed on this Deck.",
            description: "App Store, a notice at the bottom of the screen when the Deck refused to install a widget; name is the widget's name",
            values: { name: name },
        ),
        (WidgetInstallStatus::Unavailable, RequestKind::Remove) => format_message!(
            intl,
            default_message: "{name} can't be removed.",
            description: "App Store, a notice at the bottom of the screen when the Deck refused to remove a widget, such as one that ships with it; name is the widget's name",
            values: { name: name },
        ),
        (WidgetInstallStatus::Unavailable, RequestKind::Update) => format_message!(
            intl,
            default_message: "There is nothing to update.",
            description: "App Store, a notice at the bottom of the screen when an update found every widget it names already at its newest version",
        ),
        (WidgetInstallStatus::Failed, RequestKind::Install) => format_message!(
            intl,
            default_message: "Installing {name} failed.",
            description: "App Store, a notice at the bottom of the screen when the user allowed an install but it did not complete; name is the widget's name",
            values: { name: name },
        ),
        (WidgetInstallStatus::Failed, RequestKind::Remove) => format_message!(
            intl,
            default_message: "Removing {name} failed.",
            description: "App Store, a notice at the bottom of the screen when the user allowed a removal but it did not complete; name is the widget's name",
            values: { name: name },
        ),
        (WidgetInstallStatus::Failed, RequestKind::Update) => format_message!(
            intl,
            default_message: "The update failed. Your widgets stay as they were.",
            description: "App Store, a notice at the bottom of the screen when the user allowed an update but it did not complete; the widgets keep their versions",
        ),
    })
}

/// Takes the store off the screen it was raised over, showing the scene it covered again.
fn close() {
    use bmc_wasm_sdk::ufmt;
    if !store::close() {
        bmc_wasm_sdk::log_warn!("app-store: the host refused to close the store");
    }
}

#[cfg(test)]
mod tests {
    use bmc_wasm_sdk::wasm_test;

    use super::*;

    #[wasm_test]
    fn a_failed_picture_is_fetched_again_once_retried() {
        let mut pictures = Pictures::default();
        pictures.want("https://example.test/card.png", Fit::Cover { w: 4, h: 4 });
        pictures.kept[0].state = Some(Picturing::Failed);
        assert_eq!(pictures.next(), None, "a failed picture waits");

        pictures.retry_failed();

        assert_eq!(pictures.next(), Some(0));
    }
}
