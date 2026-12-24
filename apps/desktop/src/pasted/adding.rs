//! The dialog that adds a key to a message on purpose, typed or read from a password manager.

use crucible_kit::{Button, Kind, Look, Sunk};
use crucible_proto::{FoundKey, SecretReference, is_key_name, key_in};
use crucible_theme::font;
use rune::{El, LiveRegion, TextEdit, Tx, col, row, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::settings::secret_source as source;
use crate::sheet::Sheet;

/// The field for the key, which is never read aloud or shown.
const VALUE: &str = "new-key-value";
const WIDTH: f32 = 448.0;

#[derive(Default)]
pub struct Adding {
    pub value: TextEdit,
    place: TextEdit,
    pub name: TextEdit,
    /// Whether the user wrote the name. Until then it follows from the key.
    named: bool,
    /// The account of the password manager it is read from.
    store: Option<String>,
    /// Whether somebody wanted to go on with a place that is none.
    misplaced: bool,
}

impl Adding {
    fn from(&self) -> Option<SecretReference> {
        let store = self.store.clone()?;
        Some(SecretReference { store, path: self.place.text.trim().to_owned() })
    }
}

impl App {
    pub fn can_add_key(&self) -> bool {
        self.link.is_some() && self.question().is_none()
    }

    pub fn add_key(&mut self, tx: &mut Tx) {
        self.ask_secret_stores();
        self.pasted.adding = Some(Adding::default());
        tx.focus_when_shown(VALUE, false);
    }

    /// What is wrong with the name, once there is one.
    fn new_key_problem(&self, name: &str) -> Option<fn(&crucible_kit::Texts) -> &'static str> {
        match name {
            "" => None,
            _ if !is_key_name(name) => Some(|it| it.bad_key_name),
            _ if self.is_key_name_taken(name) => Some(|it| it.key_name_taken),
            _ => None,
        }
    }

    fn can_keep_new_key(&self, adding: &Adding) -> bool {
        let given = if adding.store.is_some() { &adding.place } else { &adding.value };
        let name = adding.name.text.trim();
        !given.text.trim().is_empty() && !name.is_empty() && self.new_key_problem(name).is_none()
    }

    fn keep_new_key(&mut self) {
        let Some(adding) = self.pasted.adding.take() else { return };
        let from = adding.from();
        let misplaced = from.as_ref().is_some_and(|it| !it.is_fine());
        if misplaced || !self.can_keep_new_key(&adding) {
            self.pasted.adding = Some(Adding { misplaced, ..adding });
            return;
        }
        let value = match &from {
            Some(from) => from.path.clone(),
            // Of a line `NAME=key` only the key is kept.
            None => {
                let typed = adding.value.text.trim();
                key_in(typed).map_or_else(|| typed.to_owned(), |it| it.value)
            }
        };
        let found = FoundKey { name: adding.name.text.trim().to_owned(), line: value.clone(), value };
        self.pasted.add(self.open, found, from, true);
        self.secure_keys();
    }

    fn key_typed(&mut self) {
        if let Some(it) = self.pasted.adding.as_mut().filter(|it| !it.named) {
            let name = key_in(&it.value.text).map(|it| it.name).unwrap_or_default();
            it.name = TextEdit::new(name);
        }
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(adding) = &app.pasted.adding else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.placeholder;
    let input = |edit, name: &str, hint: &str, of: fn(&mut Adding) -> &mut TextEdit| {
        TextInput::new(edit)
            .label(name)
            .placeholder(hint)
            .width(None)
            .on_edit(move |app: &mut App| of(app.pasted.adding.get_or_insert_default()))
            .on_submit(|app: &mut App, _| app.keep_new_key())
    };
    let named = |it: &str| text(it.to_owned()).font(font::UI_MEDIUM).color(t.foreground);
    let said = |it: &str, ink| text(it.to_owned()).key("problem").font(font::UI).color(ink).wrap();
    let value = match &adding.store {
        None => input(&adding.value, texts.key_value, texts.paste_secret, |it| &mut it.value)
            .secure()
            .on_change(|app: &mut App, _: &mut Tx| app.key_typed())
            .build(&kit)
            .sunk_line(look)
            .key(VALUE),
        Some(_) => input(&adding.place, texts.key_value, "op://vault/item/field", |it| {
            it.misplaced = false;
            &mut it.place
        })
        .build(&kit)
        .sunk_line(look)
        .key("new-key-place"),
    };
    let value = if adding.misplaced { value.border(1.0, t.destructive) } else { value };
    // Those of this computer are of no use elsewhere.
    let stores = app.elsewhere().is_none() && source::offered(app, adding.store.as_deref());
    let source = stores.then(|| {
        let choose = |app: &mut App, store, _: &mut Tx| {
            if let Some(it) = &mut app.pasted.adding {
                (it.store, it.misplaced) = (store, false);
            }
        };
        let chosen = adding.store.as_deref();
        source::pick(app, look, "new-key-source".into(), texts.key_value, chosen, choose, layer)
    });
    let misplaced = adding.misplaced.then(|| {
        let said = said(texts.bad_secret_reference, look.theme.error);
        said.role("alert").live_region(LiveRegion::Assertive)
    });
    let value = row().w_full().gap(6.0).center_y().children(source).child(value.grow(1.0).min_w(0.0));
    let value =
        col().key("value").w_full().gap(6.0).child(named(texts.key_value)).child(value).children(misplaced);
    let name = input(&adding.name, texts.name, "API_KEY", |it| {
        it.named = true;
        &mut it.name
    });
    let name = name.build(&kit).sunk_line(look).key("new-key-name").w_full();
    let problem = app.new_key_problem(adding.name.text.trim()).map(|it| said(it(texts), t.muted_foreground));
    let name = col().key("name").w_full().gap(6.0).child(named(texts.name)).child(name).children(problem);
    let back = |app: &mut App| app.pasted.adding = None;
    let cancel = Button::new(texts.cancel).kind(Kind::GhostMuted).build(look, back).key("cancel");
    let act = Button::new(texts.add_to_message).kind(Kind::Main).enabled(app.can_keep_new_key(adding));
    Sheet {
        key: "add-key",
        title: texts.add_key,
        why: texts.keys_kept_apart,
        width: WIDTH,
        body: Some(col().w_full().gap(12.0).child(value).child(name)),
        buttons: vec![cancel, act.build(look, App::keep_new_key).key("act")],
        back,
    }
    .closable(look, layer);
}
