//! How each screen looks.

use std::ops::Range;

use completoad_core::i18n::TextId;
use gpui::{
    BoxShadow, Context, Div, ElementId, Entity, FontWeight, HighlightStyle, Rgba, Role,
    SharedString, Stateful, StyledText, Svg, Text, Window, div, prelude::*, px, relative, svg,
};

use super::{Action, Connect, FocusNext, FocusPrevious, Home, Importing, Kind, Notice, Screen};
use crate::{
    brand,
    colors::Colors,
    text_field::{Submit, TextField},
    title_bar::{self, title_bar},
};

/// How much a button stands out.
#[derive(Clone, Copy)]
pub enum Style {
    Main,
    Quiet,
    /// It cannot be used now.
    Off,
}

/// Where Steam gives a person their key.
pub const KEY_PAGE: &str = "https://steamcommunity.com/dev/apikey";

/// A steaming cup, which is our own drawing and not the logo of Steam.
const CUP: &[u8] = include_bytes!("../../assets/steam-cup.svg");

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(cx);
        div()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|home, _: &Submit, window, cx| home.connect(window, cx)))
            .size_full()
            .relative()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(brand::TEXT_FONT)
            .font_features(brand::even_digits())
            .text_size(px(15.))
            .line_height(relative(1.45))
            .child(match &self.screen {
                Screen::Closed(closed) => self.closed(closed, &colors, cx),
                Screen::Opening => div(),
                Screen::Connect(connect) => self.connect_screen(connect, &colors, cx),
                Screen::Importing(importing) => self.importing(importing, &colors, cx),
                Screen::Ready(problem) => self.ready(self.notice(*problem), &colors, cx),
            })
            .children(title_bar(&self.texts, window, cx))
    }
}

impl Home {
    fn connect_screen(&self, connect: &Connect, colors: &Colors, cx: &mut Context<Self>) -> Div {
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
            .child(cup(colors))
            .child(self.title(TextId::ConnectTitle))
            .child(
                div()
                    .text_size(px(16.))
                    .child(self.text(TextId::ConnectIntro)),
            )
            .child(div().flex_1())
            .child(note(TextId::ConnectNoteKey))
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
            .child(self.tall_button(Action::OpenPage, false, colors, cx));
        let help = |text| {
            div()
                .text_size(px(14.))
                .line_height(relative(1.4))
                .text_color(colors.muted)
                .child(self.text(text))
        };
        let key = self
            .field(TextId::ConnectKey, &self.key_field)
            .children(self.field_problem(connect.key_problem, colors));
        // A problem with the link already says how it starts.
        let help = connect
            .profile_problem
            .is_none()
            .then(|| help(TextId::ConnectProfileHelp));
        let profile = self
            .field(TextId::ConnectProfile, &self.profile_field)
            .children(help)
            .children(self.field_problem(connect.profile_problem, colors));
        let steps = div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(self.step(1, colors, open_page))
            .child(self.step(
                2,
                colors,
                self.with_bold_words(TextId::ConnectStepRegister, colors.text),
            ))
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

    /// What goes under the steps: the button, or what happened when it was used.
    fn outcome(&self, connect: &Connect, colors: &Colors, cx: &mut Context<Self>) -> Div {
        let under_the_text = div().pl(px(38.)).flex().flex_col().gap(px(12.));
        if connect.checking {
            let checking = self.card(Kind::Wait, TextId::ConnectChecking, None, colors, cx);
            return under_the_text.child(checking);
        }
        let problem = connect.problem;
        let submit = problem.is_none().then_some(Action::Connect);
        let cancel = self.saved.is_some().then_some(Action::Cancel);
        under_the_text
            .children(problem.map(|problem| self.notice_card(problem, colors, cx)))
            .child(self.buttons([submit, cancel], problem.is_none(), colors, cx))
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
            .child(div().flex_1().min_w_0().child(self.text(problem)));
        Some(problem)
    }

    fn importing(&self, importing: &Importing, colors: &Colors, cx: &mut Context<Self>) -> Div {
        let progress = importing.progress.as_ref();
        let (done, total) = progress.map_or((0, 0), |progress| (progress.done, progress.total));
        let fraction = if total == 0 {
            0.
        } else {
            f64::from(done) / f64::from(total)
        };
        let label = self.texts.get(TextId::ImportProgress { done, total });

        let bar = div()
            .id("progress")
            .role(Role::ProgressIndicator)
            .aria_numeric_value(f64::from(done))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(f64::from(total))
            .h(px(10.))
            .rounded(px(5.))
            .overflow_hidden()
            .bg(colors.line)
            .child(
                div()
                    .h_full()
                    .w(relative(fraction as f32))
                    .rounded(px(5.))
                    .bg(colors.progress),
            );
        // It keeps its place while the list of games arrives.
        let current = div()
            .h(px(22.))
            .children(progress.is_some().then(|| accessible(label)));
        let pause = importing.pause.as_ref().map(|pause| {
            let text = TextId::ImportPause {
                seconds: pause.seconds,
            };
            self.card(Kind::Wait, text, None, colors, cx)
        });
        centered(px(18.))
            .child(cup(colors))
            .child(self.title(TextId::ImportTitle))
            .child(bar)
            .child(current)
            .children(pause)
            .child(
                div()
                    .text_color(colors.muted)
                    .child(self.text(TextId::ImportNote)),
            )
            .map(in_the_middle)
    }

    fn ready(&self, notice: Option<Notice>, colors: &Colors, cx: &mut Context<Self>) -> Div {
        // The button of the notice is not repeated below.
        let offered = notice.map(|notice| notice.action);
        let others = [Action::Sync, Action::ChangeKey]
            .map(|action| (offered != Some(action)).then_some(action));
        centered(px(24.))
            .child(cup(colors))
            .child(self.title(TextId::ReadyTitle))
            .child(self.numbers(colors))
            .children(notice.map(|notice| self.notice_card(notice, colors, cx)))
            .child(self.buttons(others, notice.is_none(), colors, cx))
            .map(in_the_middle)
    }

    fn numbers(&self, colors: &Colors) -> Div {
        let overview = &self.overview;
        let numbers = div()
            .flex()
            .gap(px(16.))
            .py(px(20.))
            .border_t_1()
            .border_b_1()
            .border_color(colors.line);
        if overview.games == 0 {
            return numbers.child(self.text(TextId::LibraryEmpty));
        }
        let number = |id: &'static str, count: u32, label: TextId| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(34.))
                        .line_height(relative(1.1))
                        .font_weight(FontWeight::BOLD)
                        .child(accessible(self.texts.number(count))),
                )
                .child(div().text_color(colors.muted).child(self.text(label)))
        };
        let (games, completed, achievements) =
            (overview.games, overview.completed, overview.achievements);
        numbers
            .child(number("games", games, TextId::ReadyGames { count: games }))
            .child(number(
                "completed",
                completed,
                TextId::ReadyCompleted { count: completed },
            ))
            .child(number(
                "achievements",
                achievements,
                TextId::ReadyAchievements {
                    count: achievements,
                },
            ))
    }

    fn notice_card(
        &self,
        notice: Notice,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.card(notice.kind, notice.text, Some(notice.action), colors, cx)
    }

    /// A notice. It always says of what kind it is, because not everyone tells the colors apart.
    fn card(
        &self,
        kind: Kind,
        text: TextId,
        action: Option<Action>,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (label, color, background, role): (_, Rgba, Rgba, _) = match kind {
            Kind::Error => (
                TextId::NoticeError,
                colors.error,
                colors.error_background,
                Role::Alert,
            ),
            Kind::Warning => (
                TextId::NoticeWarning,
                colors.warning,
                colors.warning_background,
                Role::Status,
            ),
            Kind::Wait => (
                TextId::NoticeWait,
                colors.progress,
                colors.panel,
                Role::Status,
            ),
        };
        div()
            .id("notice")
            .role(role)
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(20.))
            .py(px(18.))
            .rounded(px(10.))
            .bg(background)
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(self.text(label)),
            )
            .child(
                div()
                    .text_size(px(17.))
                    .line_height(relative(1.4))
                    .child(self.text(text)),
            )
            .children(
                action.map(|action| self.buttons([Some(action)], true, colors, cx).pt(px(4.))),
            )
    }

    /// A row of buttons. The first one can stand out from the rest.
    fn buttons<const COUNT: usize>(
        &self,
        actions: [Option<Action>; COUNT],
        first_stands_out: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        let actions = actions.into_iter().flatten().enumerate();
        div().flex().gap(px(12.)).children(
            actions
                .map(|(index, action)| {
                    self.tall_button(action, first_stands_out && index == 0, colors, cx)
                })
                .collect::<Vec<_>>(),
        )
    }

    fn tall_button(
        &self,
        action: Action,
        stands_out: bool,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let style = if stands_out {
            Style::Main
        } else {
            Style::Quiet
        };
        self.button(action, style, colors, cx)
            .min_h(px(44.))
            .px(px(18.))
    }

    pub(super) fn button(
        &self,
        action: Action,
        style: Style,
        colors: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, label) = match action {
            Action::OpenPage => ("open-page", TextId::ConnectOpenPage),
            Action::Connect => ("connect", TextId::ConnectSubmit),
            Action::ChangeKey => ("change-key", TextId::ButtonChangeKey),
            Action::Cancel => ("cancel", TextId::ButtonCancel),
            Action::Sync => ("sync", TextId::ButtonSync),
            Action::Continue => ("continue", TextId::ButtonContinue),
            Action::Retry => ("retry", TextId::ButtonRetry),
            Action::OpenAgain => ("open-again", TextId::ButtonOpenAgain),
            Action::OpenFolder => ("open-folder", TextId::ButtonOpenFolder),
            Action::Download => ("download", TextId::ButtonDownload),
            Action::Quit => ("quit", TextId::ButtonClose),
        };
        let (background, hover, color) = match style {
            Style::Main | Style::Off => (colors.brand, colors.brand_hover, colors.on_brand),
            Style::Quiet => (colors.panel, colors.line, colors.text),
        };
        let ring = focus_ring(colors);
        let label = self.texts.get(label);
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Button)
            .aria_label(label.clone())
            .flex_none()
            .min_h(px(36.))
            .flex()
            .items_center()
            .px(px(14.))
            .py(px(6.))
            .rounded(px(7.))
            .bg(background)
            .text_color(color)
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(relative(1.3))
            .child(label)
            .map(|button| match style {
                Style::Off => button.aria_disabled(true).opacity(0.55),
                Style::Main | Style::Quiet => button
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(|button| button.bg(hover))
                    .focus_visible(|button| button.shadow(ring))
                    .on_click(cx.listener(move |home, _, window, cx| home.run(action, window, cx))),
            })
    }

    pub(super) fn title(&self, text: TextId) -> Stateful<Div> {
        let text = self.texts.get(text);
        div()
            .id("title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(text.clone())
            .text_size(px(34.))
            .line_height(relative(1.1))
            .font_weight(FontWeight::BOLD)
            .child(text)
    }

    fn text(&self, text: TextId) -> Text {
        accessible(self.texts.get(text))
    }

    /// A text that has some words between `**`.
    pub(super) fn with_bold_words(&self, text: TextId, bold_color: Rgba) -> Stateful<Div> {
        let (text, bold) = with_bold(&self.texts.get(text));
        let style = HighlightStyle {
            color: Some(bold_color.into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        div()
            .id("with-bold-words")
            .role(Role::Label)
            .aria_label(text.clone())
            .child(
                StyledText::new(text).with_highlights(bold.into_iter().map(|word| (word, style))),
            )
    }
}

/// Goes around what has the focus of the keyboard, without moving anything.
pub fn focus_ring(colors: &Colors) -> Vec<BoxShadow> {
    ring(colors.background, colors.text)
}

fn ring(gap: Rgba, color: Rgba) -> Vec<BoxShadow> {
    let around =
        |color: Rgba, width| BoxShadow::new(px(0.), px(0.), color.into()).spread_radius(px(width));
    vec![around(color, 4.), around(gap, 2.)]
}

/// Takes the `**` out of a text, and says where the words between them are.
pub fn with_bold(text: &str) -> (String, Vec<Range<usize>>) {
    let mut plain = String::new();
    let mut bold = Vec::new();
    for (index, part) in text.split("**").enumerate() {
        let start = plain.len();
        plain.push_str(part);
        if index % 2 == 1 {
            bold.push(start..plain.len());
        }
    }
    (plain, bold)
}

/// A text that a screen reader can read. A text on its own needs an id for that.
pub fn accessible(text: impl Into<SharedString>) -> Text {
    let text = text.into();
    Text::new(ElementId::Name(text.clone()), text)
}

fn cup(colors: &Colors) -> Svg {
    svg()
        .data(CUP)
        .flex_none()
        .size(px(52.))
        .text_color(colors.steam)
}

fn centered(gap: gpui::Pixels) -> Div {
    div().w(px(520.)).flex().flex_col().gap(gap)
}

fn in_the_middle(content: Div) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(content)
}
