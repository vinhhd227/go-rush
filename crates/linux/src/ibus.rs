//! What IBus asks of an engine, over its own D-Bus

use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

use gorush_app::{Method, Settings};
use zbus::object_server::SignalEmitter;
use zbus::{connection, fdo, interface, ObjectPath, ObjectServer, OwnedObjectPath, Variant};

use crate::compose::{Action, Composer, Key};
use crate::keymap;

/// As in res/gorush.xml
const NAME: &str = "io.github.vinhhd227.GoRush";
const FACTORY: &str = "/org/freedesktop/IBus/Factory";

/// The app tells what is around the caret, and can take some of it away
const CAN_ERASE: u32 = 1 << 5;
const BACKSPACE: u32 = 0xFF08;
/// Where Backspace is on the keyboard, as Linux counts
const BACKSPACE_CODE: u32 = 14;
/// Kinds of fields
const PASSWORD: u32 = 8;
const PIN: u32 = 9;

/// GTK resets the input method when it has handled a Backspace itself. That says nothing about the
/// caret, unlike the reset after a click.
const RESET_AFTER_BACKSPACE: Duration = Duration::from_millis(200);

const TOGGLE: &str = "vietnamese";
const METHODS: [(&str, Method); 2] = [("telex", Method::Telex), ("vni", Method::Vni)];

pub fn run() -> zbus::Result<()> {
    gorush_app::load_dictionaries();
    zbus::block_on(async {
        let connection = connection::Builder::ibus()
            .serve_at(FACTORY, Factory)
            .name(NAME)
            .build()
            .await?;
        // IBus is gone then
        connection.closed().await;
        Ok(())
    })
}
struct Factory;

#[interface(name = "org.freedesktop.IBus.Factory")]
impl Factory {
    async fn create_engine(
        &self,
        _name: &str,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> fdo::Result<OwnedObjectPath> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Relaxed);
        let path = ObjectPath::try_from(format!("/org/freedesktop/IBus/Engine/GoRush/{number}"))
            .map_err(|error| fdo::Error::Failed(error.to_string()))?;
        server.at(&path, Engine::new()).await?;
        server.at(&path, Service).await?;
        Ok(path.into())
    }
}

struct Service;

#[interface(name = "org.freedesktop.IBus.Service")]
impl Service {
    async fn destroy(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        server.remove::<Engine, _>(emitter.path()).await?;
        Ok(())
    }
}

/// One for every field, or one for all: that is up to IBus
struct Engine {
    composer: Composer,
    can_erase: bool,
    secret: bool,
    /// When the settings read last were written
    settings_of: Option<SystemTime>,
    /// When the app got a Backspace, if that was the last key
    backspace_at: Option<Instant>,
}

fn written() -> Option<SystemTime> {
    fs::metadata(Settings::path()).ok()?.modified().ok()
}

impl Engine {
    fn new() -> Self {
        Self {
            composer: Composer::new(Settings::load(&Settings::path()).unwrap_or_default()),
            can_erase: false,
            secret: false,
            settings_of: written(),
            backspace_at: None,
        }
    }

    /// Another engine, or the user, may have changed the file
    fn follow_settings(&mut self) {
        let written = written();
        if written != self.settings_of {
            self.settings_of = written;
            if let Some(settings) = Settings::load(&Settings::path()) {
                self.composer.apply(settings);
            }
        }
    }

    async fn change(
        &mut self,
        emitter: &SignalEmitter<'_>,
        change: impl FnOnce(&mut Settings),
    ) -> zbus::Result<()> {
        let (settings, saved) = Settings::update(&Settings::path(), change);
        if let Err(error) = saved {
            eprintln!("Gõ Rush: không lưu được cài đặt: {error}");
        }
        self.settings_of = written();
        let actions = self.composer.apply(settings);
        self.act(emitter, actions).await?;
        for property in properties(self.composer.settings()) {
            Self::update_property(emitter, property).await?;
        }
        Ok(())
    }

    async fn toggle(&mut self, emitter: &SignalEmitter<'_>) -> zbus::Result<()> {
        let vietnamese = !self.composer.settings().vietnamese;
        self.change(emitter, |settings| settings.choose(vietnamese, None))
            .await
    }

    async fn act(&self, emitter: &SignalEmitter<'_>, actions: Vec<Action>) -> zbus::Result<()> {
        for action in actions {
            match action {
                Action::Erase(count) if self.can_erase => {
                    let count = count as u32;
                    Self::delete_surrounding_text(emitter, -(count as i32), count).await?;
                }
                Action::Erase(count) => {
                    for _ in 0..count {
                        for state in [0, keymap::RELEASE] {
                            Self::forward_key_event(emitter, BACKSPACE, BACKSPACE_CODE, state)
                                .await?;
                        }
                    }
                }
                Action::Commit(text) => Self::commit_text(emitter, ibus_text(&text)).await?,
                Action::Show(text) => {
                    // The app keeps it when the user clicks elsewhere
                    const KEEP: u32 = 1;
                    let length = text.chars().count() as u32;
                    let visible = length > 0;
                    let mode = if visible { KEEP } else { 0 };
                    Self::update_preedit_text(emitter, ibus_text(&text), length, visible, mode)
                        .await?;
                }
            }
        }
        Ok(())
    }
}

// One call after the other, or keys could overtake each other
#[interface(name = "org.freedesktop.IBus.Engine", spawn = false)]
impl Engine {
    async fn process_key_event(
        &mut self,
        keyval: u32,
        _keycode: u32,
        state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<bool> {
        if self.secret {
            return Ok(false);
        }
        if keymap::is_state_key(keyval) {
            let (before, after) = (keymap::modifiers(state), keymap::after(keyval, state));
            let (toggled, actions) = self.composer.modifiers_changed(before, after);
            self.act(&emitter, actions).await?;
            if toggled {
                self.toggle(&emitter).await?;
            }
            return Ok(false);
        }
        if state & keymap::RELEASE != 0 {
            return Ok(false);
        }
        let (press, typed) = keymap::press(keyval, state);
        let (key, actions) = self.composer.key_down(press, typed);
        let passed_backspace = keyval == BACKSPACE && key == Key::Passed;
        self.backspace_at = passed_backspace.then(Instant::now);
        self.act(&emitter, actions).await?;
        if key == Key::Toggled {
            self.toggle(&emitter).await?;
        }
        Ok(key != Key::Passed)
    }

    async fn focus_in(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.composer.forget();
        self.follow_settings();
        let list = properties(self.composer.settings());
        Self::register_properties(&emitter, property_list(list)).await?;
        Ok(())
    }

    fn focus_out(&mut self) {
        self.composer.forget();
    }

    fn reset(&mut self) {
        let backspace_at = self.backspace_at.take();
        if backspace_at.is_none_or(|at| at.elapsed() > RESET_AFTER_BACKSPACE) {
            self.composer.forget();
        }
    }

    fn enable(&mut self) {
        self.composer.forget();
        self.follow_settings();
    }

    fn disable(&mut self) {
        self.composer.forget();
    }

    fn set_capabilities(&mut self, capabilities: u32) {
        self.can_erase = capabilities & CAN_ERASE != 0;
    }

    async fn property_activate(
        &mut self,
        name: &str,
        _state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        if name == TOGGLE {
            self.toggle(&emitter).await?;
        } else if let Some((_, method)) = METHODS.into_iter().find(|method| method.0 == name) {
            if self.composer.settings().method != method {
                self.change(&emitter, |settings| settings.method = method)
                    .await?;
            }
        }
        Ok(())
    }

    fn set_cursor_location(&self, _x: i32, _y: i32, _width: i32, _height: i32) {}

    fn set_surrounding_text(&self, _text: Variant<'_>, _caret: u32, _anchor: u32) {}

    fn property_show(&self, _name: &str) {}

    fn property_hide(&self, _name: &str) {}

    fn candidate_clicked(&self, _index: u32, _button: u32, _state: u32) {}

    fn page_up(&self) {}

    fn page_down(&self) {}

    fn cursor_up(&self) {}

    fn cursor_down(&self) {}

    #[zbus(property)]
    fn content_type(&self) -> (u32, u32) {
        (0, 0)
    }

    #[zbus(property)]
    fn set_content_type(&mut self, purpose_and_hints: (u32, u32)) {
        self.secret = matches!(purpose_and_hints.0, PASSWORD | PIN);
    }

    #[zbus(signal)]
    async fn commit_text(emitter: &SignalEmitter<'_>, text: Variant<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn update_preedit_text(
        emitter: &SignalEmitter<'_>,
        text: Variant<'_>,
        caret: u32,
        visible: bool,
        mode: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn delete_surrounding_text(
        emitter: &SignalEmitter<'_>,
        offset: i32,
        count: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn forward_key_event(
        emitter: &SignalEmitter<'_>,
        keyval: u32,
        keycode: u32,
        state: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn register_properties(
        emitter: &SignalEmitter<'_>,
        properties: Variant<'_>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn update_property(
        emitter: &SignalEmitter<'_>,
        property: Variant<'_>,
    ) -> zbus::Result<()>;
}

/// Every object of IBus starts with its type and what may be attached to it
fn nothing_attached() -> HashMap<String, Variant<'static>> {
    HashMap::new()
}

fn ibus_text(text: &str) -> Variant<'static> {
    let attributes = ("IBusAttrList", nothing_attached(), Vec::<Variant>::new());
    Variant::from((
        "IBusText",
        nothing_attached(),
        text.to_owned(),
        Variant::from(attributes),
    ))
}

fn property_list(properties: Vec<Variant<'static>>) -> Variant<'static> {
    Variant::from(("IBusPropList", nothing_attached(), properties))
}

/// The menu next to the name of the input method
fn properties(settings: &Settings) -> Vec<Variant<'static>> {
    const SWITCH: u32 = 1;
    const CHOICE: u32 = 2;
    let property = |name: &'static str, kind: u32, label: &str, on: bool, symbol: &str| {
        Variant::from((
            "IBusProperty",
            nothing_attached(),
            name,
            kind,
            ibus_text(label),
            "",
            ibus_text(""),
            true,
            true,
            on as u32,
            property_list(Vec::new()),
            ibus_text(symbol),
        ))
    };
    let symbol = if settings.vietnamese { "V" } else { "E" };
    let mut list = vec![property(
        TOGGLE,
        SWITCH,
        "Gõ tiếng Việt",
        settings.vietnamese,
        symbol,
    )];
    list.extend(METHODS.map(|(name, method)| {
        property(name, CHOICE, method.name(), settings.method == method, "")
    }));
    list
}
