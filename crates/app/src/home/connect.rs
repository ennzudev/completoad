//! The screen that connects Steam, step by step.

use completoad_core::{
    i18n::TextId,
    steam::{Key, Profile},
};
use gpui::{
    Context, Div, Entity, Focusable, FontWeight, Role, Stateful, Window, div, prelude::*, px,
    relative,
};

use super::{
    Action, Home, Screen,
    key::{Refused, profile_link},
    notice::Trouble,
    view::{Style, cup},
};
use crate::{colors::Colors, text_field::TextField, title_bar};

pub struct Connect {
    pub back: Back,
    pub checking: bool,
    pub key_problem: Option<TextId>,
    pub profile_problem: Option<TextId>,
    /// One that is not about what a field says.
    pub problem: Option<Problem>,
}

/// Where the person was before.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Back {
    /// The last screen with games.
    Games,
    Settings,
}

/// Something to tell, and what can be done about it.
#[derive(Clone)]
pub struct Problem {
    text: TextId,
    action: Action,
}

impl Connect {
    pub fn new(back: Back) -> Self {
        Self {
            back,
            checking: false,
            key_problem: None,
            profile_problem: None,
            problem: None,
        }
    }

    pub fn refused(refused: Refused, back: Back) -> Self {
        let text = refused.text();
        let with_action = |action| Self {
            problem: Some(Problem {
                text: text.clone(),
                action,
            }),
            ..Self::new(back)
        };
        match refused {
            Refused::BySteam(Trouble::ProfileNotFound | Trouble::OtherAccount) => Self {
                profile_problem: Some(text),
                ..Self::new(back)
            },
            Refused::BySteam(Trouble::KeyRejected) => with_action(Action::ClearKey),
            Refused::BySteam(_) | Refused::BySystem => with_action(Action::ConnectAgain),
        }
    }
}

impl Home {
    /// Opens the screen without a key and with the link of the account, if there is one.
    pub(super) fn open_connect(
        &mut self,
        profile_problem: Option<TextId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let back = match &self.screen {
            Screen::Connect(connect) => connect.back,
            Screen::Settings => Back::Settings,
            Screen::Shelf | Screen::Pinned | Screen::Closed(_) | Screen::Game(_) => Back::Games,
        };
        self.key_field
            .update(cx, |field, cx| field.set_text("", cx));
        if let Some(link) = self.account().map(profile_link) {
            self.profile_field
                .update(cx, |field, cx| field.set_text(link, cx));
        }
        let connect = Connect {
            profile_problem,
            ..Connect::new(back)
        };
        self.show(Screen::Connect(connect), window, cx);
    }

    /// Checks the key and the profile.
    pub(super) fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Connect(Connect {
            checking: false,
            back,
            ..
        }) = self.screen
        else {
            return;
        };
        let key = Key::parse(self.key_field.read(cx).text());
        let profile = Profile::parse(self.profile_field.read(cx).text());
        let (key, profile) = match (key, profile) {
            (Some(key), Some(profile)) => (key, profile),
            (key, profile) => {
                let problems = Connect {
                    key_problem: key.is_none().then_some(TextId::ProblemKeyMalformed),
                    profile_problem: profile
                        .is_none()
                        .then_some(TextId::ProblemProfileUnrecognized),
                    ..Connect::new(back)
                };
                self.show(Screen::Connect(problems), window, cx);
                return;
            }
        };
        if !self.can_have_library() {
            return;
        }
        let checking = Connect {
            checking: true,
            ..Connect::new(back)
        };
        self.show(Screen::Connect(checking), window, cx);
        self.check_key(key, profile, window, cx);
    }

    /// Lets the person write only while nobody is checking what they wrote, and puts the cursor in
    /// what is wrong.
    pub(super) fn prepare_fields(
        &self,
        connect: &Connect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.key_field.update(cx, |field, cx| {
            field.set_enabled(!connect.checking, cx);
            field.set_invalid(connect.key_problem.is_some(), cx);
        });
        self.profile_field.update(cx, |field, cx| {
            field.set_enabled(!connect.checking, cx);
            field.set_invalid(connect.profile_problem.is_some(), cx);
        });
        if !connect.checking {
            let only_profile = connect.key_problem.is_none() && connect.profile_problem.is_some();
            let field = if only_profile {
                &self.profile_field
            } else {
                &self.key_field
            };
            window.focus(&field.focus_handle(cx), cx);
        }
    }

    pub(super) fn connect_screen(&self, connect: &Connect, cx: &mut Context<Self>) -> Div {
        let colors = &Colors::of(cx);
        let note = |text| {
            div()
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(self.text(text))
        };
        let panel = div()
            .flex_none()
            .w(px(340.))
            .h_full()
            .px(px(36.))
            .py(px(44.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .bg(colors.panel)
            .child(cup(52., colors))
            .child(self.title(TextId::ConnectTitle))
            .child(
                div()
                    .text_size(px(16.))
                    .child(self.text(TextId::ConnectIntro)),
            )
            .child(div().flex_1())
            .child(note(TextId::ConnectNoteKey))
            .child(note(TextId::ConnectNoteAuto))
            .child(note(TextId::ConnectNoteData));

        let open_page = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            // The button is taller than the text, and the number goes with the text.
            .mt(px(-11.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.text(TextId::ConnectStepOpen)),
            )
            .child(self.tall_button(Action::OpenKeyPage, Style::Quiet, cx));
        let help = |text| {
            div()
                .text_size(px(14.))
                .line_height(relative(1.4))
                .text_color(colors.muted)
                .child(self.text(text))
        };
        let key = self
            .field(TextId::ConnectKey, &self.key_field)
            .children(self.field_problem(connect.key_problem.clone(), colors));
        // A problem with the link already says how it starts.
        let help = connect
            .profile_problem
            .is_none()
            .then(|| help(TextId::ConnectProfileHelp));
        let profile = self
            .field(TextId::ConnectProfile, &self.profile_field)
            .children(help)
            .children(self.field_problem(connect.profile_problem.clone(), colors));
        let register = self.with_bold_words(TextId::ConnectStepRegister, colors.text);
        let steps = div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(self.step(1, colors, open_page))
            .child(self.step(2, colors, register))
            .child(self.step(3, colors, key))
            .child(self.step(4, colors, profile));
        let steps = div()
            .px(px(44.))
            .pt(px(44.) - title_bar::HEIGHT)
            .pb(px(36.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(steps)
            .child(self.outcome(connect, colors, cx));

        div().size_full().flex().child(panel).child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .pt(title_bar::HEIGHT)
                .child(
                    div()
                        .id("steps")
                        .size_full()
                        .overflow_y_scroll()
                        .child(steps),
                ),
        )
    }

    /// What goes under the steps: the buttons, or what happened when they were used.
    fn outcome(&self, connect: &Connect, colors: &Colors, cx: &mut Context<Self>) -> Div {
        let under_the_text = div().pl(px(38.)).flex().flex_col().gap(px(12.));
        if connect.checking {
            let checking = self.card(TextId::NoticeWait, colors.progress, colors.panel);
            return under_the_text.child(
                checking
                    .role(Role::Status)
                    .child(card_text().child(self.text(TextId::ConnectChecking))),
            );
        }
        let buttons = div().flex().gap(px(12.));
        let Some(Problem { text, action }) = connect.problem.clone() else {
            return under_the_text.child(
                buttons
                    .child(self.tall_button(Action::Connect, Style::Main, cx))
                    .child(self.tall_button(Action::Cancel, Style::Quiet, cx)),
            );
        };
        let try_again = self.tall_button(action, Style::Main, cx);
        let problem = self
            .card(TextId::NoticeError, colors.error, colors.error_background)
            .role(Role::Alert)
            .child(card_text().child(self.with_bold_words(text, colors.text)))
            .child(div().flex().pt(px(4.)).child(try_again));
        under_the_text
            .child(problem)
            .child(buttons.child(self.tall_button(Action::Cancel, Style::Quiet, cx)))
    }

    /// The buttons of this screen are taller than the others.
    fn tall_button(&self, action: Action, style: Style, cx: &mut Context<Self>) -> Stateful<Div> {
        self.button(action, style, cx).min_h(px(44.)).px(px(18.))
    }

    fn step(&self, number: u32, colors: &Colors, content: impl IntoElement) -> Stateful<Div> {
        let circle = div()
            .flex_none()
            .size(px(26.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.panel)
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD)
            .child(self.texts.number(number));
        div()
            .id(("step", number))
            .flex()
            .gap(px(12.))
            .child(circle)
            .child(div().flex_1().min_w_0().pt(px(2.)).child(content))
    }

    fn field(&self, label: TextId, field: &Entity<TextField>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.text(label)),
            )
            .child(field.clone())
    }

    fn field_problem(&self, problem: Option<TextId>, colors: &Colors) -> Option<impl IntoElement> {
        let problem = problem?;
        let label = div()
            .flex_none()
            .font_weight(FontWeight::BOLD)
            .text_color(colors.error)
            .child(self.text(TextId::NoticeError));
        let problem = div()
            .id("problem")
            .role(Role::Alert)
            .flex()
            .gap(px(8.))
            .text_size(px(14.))
            .line_height(relative(1.4))
            .child(label)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.with_bold_words(problem, colors.text)),
            );
        Some(problem)
    }

    /// It always says of what kind it is, because not everyone tells the colors apart.
    fn card(&self, kind: TextId, color: gpui::Rgba, background: gpui::Rgba) -> Stateful<Div> {
        let kind = div()
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD)
            .text_color(color)
            .child(self.text(kind));
        div()
            .id("notice")
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(20.))
            .py(px(18.))
            .rounded(px(10.))
            .bg(background)
            .child(kind)
    }
}

fn card_text() -> Div {
    div().text_size(px(17.)).line_height(relative(1.4))
}
