//! With which model, and in whose words, titles, branches, commits and pull requests are written.

use crucible_kit::{Look, Texts, ground};
use crucible_proto::{Naming, Style, Writing};
use crucible_theme::{font, size};
use rune::{El, Tx, col, row};
use rune_kit::{ControlSize, Switch, TextArea, TextAreaMetrics, TextInput};

use super::lines::{Pick, held, line_noted, line_with, put_back};
use super::looks::fold::fold;
use super::scope::{Origin, signs};
use super::{group, setting, starts};
use crate::app::App;
use crate::picker::Wish;
use crate::writing::Say;

/// The rows for titles, and `more` that is about how texts are shown. Without a daemon that writes, only that.
pub fn titles(app: &App, look: &Look, more: El, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let known = app.writing.is_some();
    let model = known.then(|| starts::model(app, Wish::Writer, look, layer));
    let words = known.then(|| {
        let field = Field {
            say: Say::Titles,
            key: "title-words",
            name: texts.title_words,
            detail: texts.title_words_detail,
            hint: texts.title_words_hint,
        };
        field.row(app, look)
    });
    let more = words.into_iter().chain([more]).collect();
    model.into_iter().chain([fold(app, look, more, |it| &mut it.writing)]).collect()
}

/// What commits and pull requests follow.
pub fn commits(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    const STYLES: [Style; 3] = [Style::Project, Style::Conventional, Style::Own];
    let (texts, now, usual) = (look.texts, &app.writing.as_ref()?.writing, Writing::default());
    let details = [texts.style_project_detail, texts.style_conventional_detail, texts.style_own_detail];
    let place = |style| STYLES.iter().position(|it| *it == style).unwrap_or(0);
    let style = Pick {
        key: "style",
        name: texts.commit_style,
        detail: Some(details[place(now.style)]),
        choices: &[texts.style_project, texts.style_conventional, texts.own_words],
        chosen: Some(place(now.style)),
        usual: place(usual.style),
        wide: 224.0,
        picture: None,
    };
    let style = style.build(app, look, layer, |app, at, _| {
        app.set_writing(|it| it.style = STYLES[at.min(STYLES.len() - 1)])
    });
    let words = (now.style == Style::Own)
        .then(|| area(app, look, Say::Style, texts.style_words, texts.style_words_hint));
    let templates = setting(
        look,
        "templates",
        texts.follows_templates,
        Some(texts.follows_templates_detail),
        &[texts.off, texts.on],
        (Some(now.templates.into()), Some(usual.templates.into())),
        |app, at, _| app.set_writing(|it| it.templates = at == 1),
    );
    let rows = vec![
        col().key("style").w_full().child(style).children(words),
        fold(app, look, vec![templates, separate(app, FORGE, look, layer)], |it| &mut it.commits),
        guides(app, look),
    ];
    let own = now.guides.then(|| {
        let words = Field {
            say: Say::Guides,
            key: "guide-words",
            name: texts.guide_words,
            detail: texts.guide_words_detail,
            hint: texts.guide_words_hint,
        };
        [separate(app, GUIDES, look, layer), words.row(app, look)]
    });
    let rows = rows.into_iter().chain(own.into_iter().flatten()).collect();
    Some(group(look, "commits", Some(texts.commits_and_pulls), rows))
}

/// Whether an agent may write guides through pull requests.
fn guides(app: &App, look: &Look) -> El {
    let (texts, on) = (look.texts, app.guides_on());
    setting(
        look,
        "guides",
        texts.review_guides,
        Some(texts.review_guides_detail),
        &[texts.off, texts.on],
        (Some(on.into()), Some(0)),
        |app, at, _| app.set_writing(|it| it.guides = at == 1),
    )
}

/// A model for some of the texts, if it is not the one for the others.
#[derive(Clone, Copy)]
struct Separate {
    wish: Wish,
    /// Who writes them otherwise.
    usual: Wish,
    key: &'static str,
    said: fn(&Texts) -> [&'static str; 3],
}

/// All that goes to the forge.
const FORGE: Separate = Separate {
    wish: Wish::ForgeWriter,
    usual: Wish::Writer,
    key: "forge-writer",
    said: |it| [it.forge_writer, it.forge_writer_detail, it.forge_writer_own],
};

const GUIDES: Separate = Separate {
    wish: Wish::GuideWriter,
    usual: Wish::GuideWriter,
    key: "guide-writer",
    said: |it| [it.guide_writer, it.guide_writer_detail, it.guide_writer_own],
};

fn separate(app: &App, it: Separate, look: &Look, layer: &mut Vec<El>) -> El {
    let Separate { wish, usual, key, said } = it;
    let [name, detail, own] = said(look.texts);
    let on = app.default_model(wish).is_some();
    let usual = app.writer(usual).cloned();
    let model = on.then(|| starts::fields(app, wish, name, look, layer).gap(8.0));
    let switch = Switch::new(on)
        .key("own")
        .label(own)
        .hide_label()
        .control_size(ControlSize::Regular)
        .disabled(!on && usual.is_none())
        .on_toggle(move |app: &mut App| {
            let own = usual.clone().filter(|_| !on);
            app.choose_default(wish, own);
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let fields = row().key("all").gap(8.0).center_y().flex_wrap().justify_end();
    line_with(look, name, Some(detail), None).key(key).child(fields.children(model).child(switch))
}

/// How the branch of a new worktree is named.
pub fn branches(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    const NAMINGS: [Naming; 3] = [Naming::Prefix, Naming::Kind, Naming::Own];
    let (texts, all, now) = (look.texts, &app.writing.as_ref()?.writing, app.writing_here()?);
    let place = |naming| NAMINGS.iter().position(|it| *it == naming).unwrap_or(0);
    let names = [texts.naming_prefix, texts.naming_kind, texts.own_words];
    let naming = Pick {
        key: "naming",
        name: texts.branch_naming,
        detail: None,
        choices: &names,
        chosen: Some(place(now.naming)),
        usual: 0,
        wide: 160.0,
        picture: None,
    };
    let naming = naming.field(app, look, layer, |app, at, _| {
        let naming = NAMINGS[at.min(NAMINGS.len() - 1)];
        match app.scope() {
            Some(_) => app.change_own_naming(|it| it.naming = Some(naming)),
            None => app.set_writing(|it| it.naming = naming),
        }
    });
    let (own, usual) = (app.own_naming(), Naming::default());
    let said = |it: Naming| names[place(it)].to_owned();
    let origin = Origin {
        key: "origin-naming",
        own: own.as_ref().and_then(|it| it.naming).map(said),
        all: (all.naming != usual).then(|| said(all.naming)),
        usual: said(usual),
        others: app.others_say(&all.projects, |it| it.naming.map(said)),
        clear: |app| app.set_writing(|it| it.projects.values_mut().for_each(|it| it.naming = None)),
    };
    let set = own.map_or(all.naming != usual, |it| it.naming.is_some());
    let back: fn(&mut App, &mut Tx) = |app, _| match app.scope() {
        Some(_) => app.change_own_naming(|it| it.naming = None),
        None => app.set_writing(|it| it.naming = Naming::default()),
    };
    let reset = Some(signs(app, look, layer, origin, set.then_some(back)));
    let note = (now.naming == Naming::Kind).then_some(texts.naming_kind_detail);
    let naming = line_noted(look, texts.branch_naming, Some(texts.branch_naming_detail), note, reset)
        .key("naming")
        .hover_group()
        .child(held(look, naming));
    let more = match now.naming {
        Naming::Prefix => Some(prefix(app, look)),
        Naming::Kind => None,
        Naming::Own => {
            let field = Field {
                say: Say::Naming,
                key: "naming-words",
                name: texts.naming_words,
                detail: texts.naming_words_detail,
                hint: texts.naming_words_hint,
            };
            Some(field.row(app, look))
        }
    };
    let rows = [naming].into_iter().chain(more).collect();
    Some(group(look, "branches", Some(texts.branches), rows))
}

fn prefix(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let reset = reset(app, look, Say::Prefix);
    let field = TextInput::new(app.said.get(Say::Prefix))
        .label(texts.branch_prefix)
        .placeholder(texts.no_prefix)
        .on_edit(|app: &mut App| app.said.edit(Say::Prefix))
        .on_submit(|app: &mut App, _| app.keep_said(Say::Prefix))
        .build(&look.theme.kit)
        .key("prefix-field")
        .w(215.0)
        .h(32.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    line_with(look, texts.branch_prefix, Some(texts.branch_prefix_detail), reset)
        .key("prefix")
        .child(held(look, kept(field, Say::Prefix)))
}

fn reset(app: &App, look: &Look, say: Say) -> Option<El> {
    let mut now = app.writing.as_ref()?.writing.clone();
    let own = app.own_naming().and_then(|mut it| say.of_project(&mut it).map(|it| it.is_some()));
    let changed = own.unwrap_or_else(|| say.of(&mut now) != say.of(&mut Writing::default()));
    changed.then(|| put_back(look, move |app, _| app.unsay(say)))
}

/// What was typed counts as soon as one is somewhere else.
fn kept(field: El, say: Say) -> El {
    row().key("field").child(field).on_focus_within_change(move |app: &mut App, within, _: &mut Tx| {
        if !within {
            app.keep_said(say);
        }
    })
}

/// What a model is told in the user's words.
struct Field<'a> {
    say: Say,
    key: &'static str,
    name: &'a str,
    detail: &'a str,
    hint: &'a str,
}

impl Field<'_> {
    fn row(self, app: &App, look: &Look) -> El {
        let line = line_with(look, self.name, Some(self.detail), reset(app, look, self.say));
        let words = area(app, look, self.say, self.name, self.hint);
        col().key(self.key).w_full().child(line.key("line")).child(words)
    }
}

/// A field of a few lines below what it is about.
fn area(app: &App, look: &Look, say: Say, label: &str, hint: &str) -> El {
    const WIDEST: f32 = 672.0;
    let t = &look.theme.t;
    let mut kit = look.theme.kit.clone();
    kit.metrics.text_area = Some(TextAreaMetrics { style: font::UI, padding: 0.0 });
    let edit = app.said.get(say);
    let words = TextArea::new(edit)
        .plain()
        .label(label)
        .placeholder(hint)
        .auto_grow(4, 12)
        .width(None)
        .on_edit(move |app: &mut App| app.said.edit(say))
        .build(&kit)
        .key("words");
    let frame = row()
        .w_full()
        .px(12.0)
        .py(6.0)
        .radius(size::CONTROL_RADIUS)
        .fill(ground(look))
        .border(1.0, if edit.focused { look.focus } else { t.input })
        .child(words.grow(1.0));
    row()
        .key("say")
        .w_full()
        .max_w(WIDEST + 32.0)
        .px(16.0)
        .pb(18.0)
        .child(held(look, kept(frame, say)).grow(1.0))
}
