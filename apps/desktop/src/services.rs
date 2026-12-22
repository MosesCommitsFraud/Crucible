//! Services for pull requests and issues that take a token of the user, on the settings page for source control.

use crucible_kit::{Look, button, working};
use crucible_proto::{Call, Failure, Service, ServiceKey, SignedIn};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, icon, row, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::settings::{led, line};

#[derive(Default)]
pub struct Services {
    /// Those there is a token for, once the daemon said it.
    pub list: Option<Vec<SignedIn>>,
    /// The one whose fields are open.
    pub open: Option<Service>,
    pub user: TextEdit,
    pub token: TextEdit,
    /// Whether the service is being asked if it takes the token.
    pub asking: bool,
    pub failed: Option<Failure>,
}

impl App {
    pub fn look_at_services(&self) {
        if let Some(link) = &self.link {
            link.services(Call::Services);
        }
    }

    pub fn services_known(&mut self, answer: Result<Vec<SignedIn>, Failure>) {
        let asked = std::mem::take(&mut self.services.asking);
        match answer {
            Ok(list) => {
                // Only a token that was taken closes the fields: the list may be asked for while one types.
                if asked {
                    self.open_service(None);
                }
                self.services.list = Some(list);
            }
            Err(failure) => self.services.failed = Some(failure),
        }
    }

    fn open_service(&mut self, service: Option<Service>) {
        let list = self.services.list.take();
        self.services = Services { list, open: service, ..Services::default() };
    }

    pub fn sign_in_to(&mut self) {
        let (Some(service), false) = (self.services.open, self.services.asking) else { return };
        let (user, token) = (self.services.user.text.trim(), self.services.token.text.trim());
        if token.is_empty() {
            return;
        }
        let key = ServiceKey { service, user: user.to_owned(), token: token.to_owned() };
        if let Some(link) = &self.link {
            link.services(Call::SignInTo { key });
        }
        (self.services.asking, self.services.failed) = (true, None);
    }

    fn sign_out_of(&mut self, service: Service) {
        if let Some(link) = &self.link {
            link.services(Call::SignOutOf { service });
        }
    }
}

struct Known {
    name: &'static str,
    detail: &'static str,
    /// Where the service makes a token.
    page: &'static str,
    user_detail: &'static str,
    token_detail: &'static str,
}

fn known(service: Service, look: &Look) -> Known {
    let texts = look.texts;
    match service {
        Service::Bitbucket => Known {
            name: "Bitbucket",
            detail: texts.bitbucket_detail,
            page: "https://id.atlassian.com/manage-profile/security/api-tokens",
            user_detail: texts.bitbucket_user_detail,
            token_detail: texts.bitbucket_token_detail,
        },
    }
}

pub fn rows(app: &App, look: &Look) -> Vec<El> {
    Service::ALL.into_iter().flat_map(|service| of(app, service, look)).collect()
}

/// A line for the service, and its fields while they are open.
fn of(app: &App, service: Service, look: &Look) -> Vec<El> {
    let (theme, texts, state) = (&look.theme, look.texts, &app.services);
    let known = known(service, look);
    let signed = state.list.as_ref().and_then(|it| it.iter().find(|it| it.service == service));
    let detail = match signed {
        Some(it) if it.name.is_empty() => texts.service_signed_in.to_owned(),
        Some(it) => format!("{} · {}", texts.service_signed_in, it.name),
        None => known.detail.to_owned(),
    };
    let open = state.open == Some(service);
    let act = match (signed, open) {
        _ if state.list.is_none() => None,
        (Some(_), _) => {
            Some(button(look, texts.service_sign_out, false, true, move |app: &mut App, _: &mut Tx| {
                app.sign_out_of(service)
            }))
        }
        (None, true) => {
            Some(button(look, texts.cancel, false, true, |app: &mut App, _: &mut Tx| app.open_service(None)))
        }
        (None, false) => Some(button(look, texts.sign_in, false, true, move |app: &mut App, _: &mut Tx| {
            app.open_service(Some(service))
        })),
    };
    let head = line(look, known.name, Some(&detail)).children(act.map(|it| it.key("act")));
    let sign = icon(&icons::WORLD, 18.0).key("sign").color(theme.muted).a11y_hidden();
    let mut rows = vec![led(sign, head).key(known.name)];
    if !open || signed.is_some() {
        return rows;
    }
    let field = |edit: &TextEdit, label: &str, hint: &str, of: fn(&mut App) -> &mut TextEdit| {
        TextInput::new(edit)
            .label(label)
            .placeholder(hint)
            .width(Some(320.0))
            .on_edit(of)
            .on_submit(|app: &mut App, _| app.sign_in_to())
    };
    let user = field(&state.user, texts.service_user, "anna@example.org", |app| &mut app.services.user);
    let token = field(&state.token, texts.service_token, "…", |app| &mut app.services.token).secure();
    let page = known.page;
    let make = button(look, texts.service_new_token, false, true, move |_: &mut App, tx: &mut Tx| {
        drop(tx.open_url(page));
    });
    let ready = !state.token.text.trim().is_empty() && !state.asking;
    let go = button(look, texts.sign_in, true, ready, App::sign_in_to).key("go");
    let end = row().key("end").w_full().px(14.0).py(10.0).gap(8.0).center_y();
    let end = end.child(make.key("make").help(page)).child(rune::spacer());
    rows.extend([
        line(look, texts.service_user, Some(known.user_detail))
            .key("user")
            .child(user.build(&theme.kit).key("field")),
        line(look, texts.service_token, Some(known.token_detail))
            .key("token")
            .child(token.build(&theme.kit).key("field")),
        end.children(state.asking.then(|| working(look, theme.muted).key("asking"))).child(go),
    ]);
    if let Some(failure) = &state.failed {
        let said = crate::reason::said(failure, texts);
        rows.push(text(said).key("failed").font(font::SMALL).color(theme.attention).wrap().px(14.0).py(10.0));
    }
    rows
}
