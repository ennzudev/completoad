//! How a game is drawn: its cover at the left, and a list with everything else.

use std::ops::Range;

use completoad_core::{
    covers::{Kind, Picture},
    detail::{Description, Missing, Unlocked},
    i18n::TextId,
    library::Store,
    shelf::Note,
};
use gpui::{
    AnyElement, AvailableSpace, Bounds, Context, Div, FontWeight, Hsla, ObjectFit, Pixels, Point,
    Rgba, Role, SharedString, Stateful, Text, Toggled, Window, canvas, div, img, list, point,
    prelude::*, px, relative, size,
};

use super::{Asked, DetailView, Row, Stop};
use crate::{
    brand::{self, Icon},
    colors::Colors,
    covers::{Place, Shown},
    home::{
        Style, accessible, around, button, cup, empty_button, keep_focus, menu_width, not_saved,
        ring, section_title,
    },
    scrollbar::scrollbar,
    shelf::{no_cover, progress_bar},
    title_bar,
};

/// The space at each side of the list.
const SIDE: f32 = 32.;
/// The most that the cover takes of the window, without the menu.
const WIDEST_COVER: f32 = 0.46;
/// Up to this width, what goes at the right of an achievement goes below it.
const NARROW: f32 = 520.;
/// The space between two sections.
const BETWEEN_SECTIONS: f32 = 34.;
/// How large the icon of an achievement is.
pub const ICON: f32 = 52.;
/// The same, among the ones that the person has.
const SMALL_ICON: f32 = 40.;
const BETWEEN_ICONS: f32 = 6.;
/// How tall the bar to jump is.
pub const JUMP: Pixels = px(46.);
const AFTER_JUMP: f32 = 8.;
/// The space above the achievement that is seen in full.
pub const ABOVE_CHOSEN: Pixels = px(14.);

/// How many icons fit in a row.
pub fn columns(width: f32) -> usize {
    let columns = (width + BETWEEN_ICONS) / (SMALL_ICON + BETWEEN_ICONS);
    columns.floor().max(1.) as usize
}

impl DetailView {
    fn is_narrow(&self) -> bool {
        self.width <= NARROW
    }

    /// The space that a row has above, inside of it.
    pub(super) fn space_above(&self, row: &Row) -> f32 {
        let has_missing = self
            .detail
            .as_ref()
            .is_some_and(|one| !one.missing.is_empty());
        if *row == Row::UnlockedTitle && has_missing {
            BETWEEN_SECTIONS
        } else {
            0.
        }
    }

    /// About how tall a row is.
    pub(super) fn height(&self, row: &Row) -> f32 {
        match row {
            Row::Top => 230. + if self.can_be_pinned() { 62. } else { 0. },
            Row::Jump => f32::from(JUMP) + AFTER_JUMP,
            Row::MissingTitle | Row::UnlockedTitle => 25. + self.space_above(row),
            Row::NeedsSync => 84.,
            Row::Missing(index) => {
                let one = self.detail.as_ref().map(|detail| &detail.missing[*index]);
                one.map_or(0., |one| self.missing_height(one))
            }
            Row::Chosen => f32::from(ABOVE_CHOSEN + self.chosen_height),
            Row::Icons(icons) => {
                let (above, below) = self.around_icons(icons);
                above + SMALL_ICON + below
            }
            Row::NoAchievements => 24.,
            Row::NotBroughtIn | Row::Unreadable => 120.,
            Row::End => 48.,
        }
    }

    /// The space above and below a row of icons.
    fn around_icons(&self, icons: &Range<usize>) -> (f32, f32) {
        let is_last = icons.end == self.unlocked();
        (
            if icons.start == 0 { 16. } else { 0. },
            if is_last { 0. } else { BETWEEN_ICONS },
        )
    }

    fn missing_height(&self, one: &Missing) -> f32 {
        let is_narrow = self.is_narrow();
        let beside = if is_narrow { 0. } else { 140. };
        let width = (self.width - ICON - 14. - beside).max(1.);
        let description = match &one.description {
            Description::Nothing | Description::Unknown => 0.,
            // The button to see it is taller than its text.
            Description::Secret(secret) if self.is_revealed(&one.store_id) => {
                lines(secret.reveal().unwrap_or_default(), width) * 20.
            }
            Description::Secret(_) => 28.,
            Description::Visible(text) => lines(text, width) * 20.,
        };
        let rarity = if is_narrow && one.rarity.is_some() {
            22.
        } else {
            0.
        };
        (22. + description + rarity).max(ICON) + 21.
    }

    fn row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(index).cloned() else {
            return div().into_any_element();
        };
        let row = match row {
            Row::Top => self.top(cx).into_any_element(),
            // They are drawn on top of the list, so here there is only their space.
            Row::Jump => div().h(JUMP + px(AFTER_JUMP)).into_any_element(),
            Row::Chosen => match self.chosen_card(cx) {
                Some(card) => {
                    let card = card.invisible();
                    div().pt(ABOVE_CHOSEN).child(card).into_any_element()
                }
                None => div().into_any_element(),
            },
            Row::MissingTitle => {
                let count = self
                    .detail
                    .as_ref()
                    .map_or(0, |one| one.missing.len() as u32);
                self.section(
                    "missing",
                    TextId::DetailMissing { count },
                    self.texts.get(TextId::DetailMissingOrder { count }),
                    cx,
                )
                .into_any_element()
            }
            Row::UnlockedTitle => {
                let count = self.texts.number(self.unlocked() as u32);
                self.section("unlocked", TextId::DetailObtained, count, cx)
                    .pt(px(self.space_above(&Row::UnlockedTitle)))
                    .into_any_element()
            }
            Row::NeedsSync => self.needs_sync(cx).into_any_element(),
            Row::Missing(place) => self.missing(place, cx).into_any_element(),
            Row::Icons(places) => {
                let icons = places.clone().map(|place| self.small_icon(place, cx));
                let (above, below) = self.around_icons(&places);
                div()
                    .flex()
                    .gap(px(BETWEEN_ICONS))
                    .pt(px(above))
                    .pb(px(below))
                    .children(icons)
                    .into_any_element()
            }
            Row::NoAchievements => div()
                .text_size(px(16.))
                .text_color(Colors::of(cx).muted)
                .child(self.text(TextId::DetailNoAchievements))
                .into_any_element(),
            Row::NotBroughtIn => {
                let retry = self.sync_button(TextId::ButtonRetry, cx);
                self.problem(
                    TextId::GameNoAchievementsYet,
                    Some(TextId::DetailNoDataYet),
                    retry,
                    cx,
                )
                .into_any_element()
            }
            Row::Unreadable => {
                let again = self
                    .button(Stop::OpenAgain, "read-again", TextId::ButtonOpenAgain, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.read(cx)));
                self.problem(TextId::LibraryUnavailable, None, again, cx)
                    .into_any_element()
            }
            Row::End => div().h(px(48.)).into_any_element(),
        };
        div()
            .id(("row", index))
            .px(px(SIDE))
            .child(row)
            .into_any_element()
    }

    fn text(&self, text: TextId) -> Text {
        accessible(self.texts.get(text))
    }

    /// The name of the game and what is known about it.
    fn top(&self, cx: &Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let detail = self.detail.as_ref();
        let name = detail.map_or(&self.game.name, |detail| &detail.name);
        let note = detail.map_or(self.game.note, |detail| detail.note);
        let title = div()
            .id("title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(name.clone())
            .mt(px(14.))
            .text_size(px(if self.is_narrow() { 32. } else { 40. }))
            .line_height(relative(1.04))
            .font_weight(FontWeight(650.))
            .child(name.clone());

        let progress = match detail {
            Some(detail) => detail.progress(),
            None => self.game.progress,
        };
        let progress = progress.filter(|_| note != Some(Note::NotBroughtIn));
        let has_progress = progress.is_some();
        let progress = progress.map(|(unlocked, total)| {
            let done = unlocked as f32 / total as f32;
            let bar = progress_bar(done, px(6.), colors.line, colors.progress);
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .mt(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(bar.w(px(220.)))
                .child(self.text(TextId::GameProgress { unlocked, total }))
        });
        let completed = detail.and_then(|detail| detail.completed);
        let completed = completed.and_then(|completed| completed.text(&self.zone));
        let completed = completed.map(|text| {
            let text = self.texts.get(text);
            // The second line starts below the mark, so each word goes on its own.
            let words: Vec<_> = text
                .split(' ')
                .map(|word| div().child(word.to_owned()))
                .collect();
            div()
                .id("completed")
                .role(Role::Label)
                .aria_label(text)
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(3.75))
                .text_color(colors.complete)
                .font_weight(FontWeight::MEDIUM)
                .child(brand::mark(colors.complete).mr(px(6. - 3.75)))
                .children(words)
        });
        let about = match note {
            Some(Note::LeftLibrary) => Some(TextId::DetailLeftLibrary),
            Some(Note::NotUpdated) => Some(TextId::DetailNotUpdated),
            Some(Note::NotBroughtIn) | None => None,
        };
        let about = about.map(|text| {
            div()
                .max_w(px(536.))
                .text_color(colors.muted)
                .child(self.text(text))
        });
        let has_notes = completed.is_some() || about.is_some();
        let above_pin = match (&about, has_notes) {
            (Some(_), _) => 12.,
            (None, true) => 18.,
            (None, false) => 22.,
        };
        let notes = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .mt(px(if has_progress { 10. } else { 16. }))
            .children(completed)
            .children(about);
        div()
            .pt(px(4.))
            .pb(px(32.))
            .child(div().flex().child(self.back(&colors, cx)))
            .child(title)
            .child(self.facts(&colors))
            .children(progress)
            .when(has_notes, |top| top.child(notes))
            .when(self.can_be_pinned(), |top| {
                let problem = (self.pin.not_saved)
                    .then(|| not_saved("pin-problem", &self.texts, &colors).max_w(px(536.)));
                let button = div().flex().mt(px(above_pin)).mb(px(4.));
                top.child(button.child(self.pin_button(cx)))
                    .children(problem)
            })
    }

    fn pin_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let (label, icon, style, color) = if self.is_pinned() {
            let text = TextId::ButtonUnpin;
            (text, Icon::PinnedFull, Style::Quiet, colors.text)
        } else {
            let text = TextId::ButtonPin;
            (text, Icon::Pinned, Style::Main, colors.on_brand)
        };
        let label = self.texts.get(label);
        empty_button("pin", label.clone(), style, true, &colors)
            .when_some(self.handles.get(&Stop::Pin), |button, handle| {
                button.track_focus(handle)
            })
            .gap(px(8.))
            .child(brand::icon(icon, color).size(px(17.)))
            .child(label)
            .on_click(cx.listener(|view, _, _, cx| view.change_pin(cx)))
    }

    fn back(&self, colors: &Colors, cx: &Context<Self>) -> Stateful<Div> {
        let label = self.texts.get(self.goes_back_to.clone());
        div()
            .id("back")
            .debug_selector(|| "back".to_owned())
            .role(Role::Button)
            .aria_label(label.clone())
            .when_some(self.handles.get(&Stop::Back), |back, handle| {
                back.track_focus(handle)
            })
            .min_h(px(32.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded(px(5.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .focus_visible(|back| back.shadow(ring(colors.background, colors.text)))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Asked::Back)))
            .child(brand::icon(Icon::Back, colors.text).size(px(16.)))
            .child(label)
    }

    /// The store, who made it, when it came out, what people think and how long it was played. What
    /// nobody knows is not there.
    fn facts(&self, colors: &Colors) -> Div {
        let store = match self.game.store {
            Store::Steam => Some(self.texts.get(TextId::StoreSteam)),
            Store::Xbox => None,
        };
        let store = store.map(|store| {
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(cup(18., colors))
                .child(accessible(store))
        });
        let detail = self.detail.as_ref();
        let facts = detail.map(|detail| {
            let known = [detail.released(), detail.reviews(), detail.playtime()];
            let known = known.into_iter().flatten().map(|text| self.texts.get(text));
            let facts = detail.details.developers.iter().cloned().chain(known);
            facts
                .enumerate()
                .map(|(index, fact)| div().id(("fact", index)).child(accessible(fact)))
        });
        div()
            .mt(px(12.))
            .flex()
            .flex_wrap()
            .gap_x(px(18.))
            .gap_y(px(2.))
            .text_size(px(14.))
            .text_color(colors.muted)
            .children(store)
            .children(facts.into_iter().flatten())
    }

    /// The title of a section, with something smaller beside it.
    fn section(
        &self,
        id: &'static str,
        title: TextId,
        beside: String,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let title = self.texts.get(title);
        let small = if self.is_narrow() { 14. } else { 15. };
        div()
            .id(id)
            .debug_selector(|| format!("title-{id}"))
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(format!("{title} {beside}"))
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(section_title(title))
            .child(
                div()
                    .text_size(px(small))
                    .line_height(relative(1.2))
                    .text_color(Colors::of(cx).muted)
                    .child(beside),
            )
    }

    /// Something that did not work, with what the person can do.
    fn problem(
        &self,
        title: TextId,
        detail: Option<TextId>,
        button: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Div {
        let title = self.texts.get(title);
        let detail = detail.map(|detail| {
            div()
                .text_color(Colors::of(cx).muted)
                .child(self.text(detail))
        });
        div()
            .child(
                section_title(title.clone())
                    .id("problem")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(title),
            )
            .children(detail)
            .child(div().flex().mt(px(14.)).child(button))
    }

    fn button(
        &self,
        stop: Stop,
        id: &'static str,
        label: TextId,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let is_on = self.takes_focus(&stop);
        let label = self.texts.get(label);
        let colors = Colors::of(cx);
        let button = button(id, label, Style::Main, is_on, &colors);
        match self.handles.get(&stop) {
            Some(handle) if is_on => button.track_focus(handle),
            Some(handle) if self.keeps_focus => keep_focus(button.track_focus(handle), &colors),
            _ => button,
        }
    }

    fn sync_button(&self, label: TextId, cx: &Context<Self>) -> Stateful<Div> {
        let is_on = self.can_sync;
        self.button(Stop::Sync, "detail-sync", label, cx)
            .when(is_on, |button| {
                button.on_click(cx.listener(|_, _, _, cx| cx.emit(Asked::Sync)))
            })
    }

    fn needs_sync(&self, cx: &Context<Self>) -> Div {
        div().pt(px(14.)).pb(px(6.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .px(px(16.))
                .py(px(12.))
                .rounded(px(9.))
                .bg(Colors::of(cx).panel)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(14.))
                        .child(self.text(TextId::DetailNeedsSync)),
                )
                .child(self.sync_button(TextId::ButtonSync, cx)),
        )
    }

    /// An achievement that the person does not have.
    fn missing(&self, place: usize, cx: &Context<Self>) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let one = &self.detail.as_ref().expect("it has achievements").missing[place];
        let rarity = one.rarity_text().map(|rarity| self.texts.get(rarity));
        // A secret is not here until the person asks for it.
        let text = match &one.description {
            Description::Visible(text) => Some(text.clone()),
            Description::Nothing | Description::Unknown | Description::Secret(_) => None,
        };
        let said = [Some(&one.name), text.as_ref(), rarity.as_ref()];
        let said: Vec<&str> = said.into_iter().flatten().map(String::as_str).collect();
        let said = said.join(", ");

        let description = match &one.description {
            Description::Secret(secret) if self.is_revealed(&one.store_id) => {
                let text = secret.reveal().map(str::to_owned);
                let text = text.unwrap_or_else(|| self.texts.get(TextId::AchievementSecretEmpty));
                Some(self.revealed_secret(one, text).into_any_element())
            }
            Description::Secret(_) => Some(self.secret_button(one, &colors, cx).into_any_element()),
            _ => text.map(|text| div().child(text).into_any_element()),
        };
        let description = description.map(|text| {
            div()
                .max_w(px(572.))
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(text)
        });
        let icon = self.icon(one.icon.clone(), ICON, cx);
        let icon = icon.debug_selector(|| format!("icon-{}", one.store_id));
        let is_marked = self.marked.as_ref() == Some(&one.store_id);
        let name = div()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(one.name.clone()),
            )
            .children(description);
        let rarity = rarity.map(|rarity| {
            div()
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(rarity)
        });
        let row = div()
            .id(SharedString::from(format!("missing-{}", one.store_id)))
            .role(Role::ListItem)
            .aria_label(said)
            .flex()
            .gap(px(14.))
            .py(px(10.))
            .border_b_1()
            .border_color(colors.line)
            .when(is_marked, |row| {
                row.relative().aria_selected(true).child(self.mark(one, cx))
            })
            .child(icon);
        if self.is_narrow() {
            // What is left of the height of the icon goes to both parts.
            row.items_start().child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(ICON))
                    .flex()
                    .flex_col()
                    .child(name.flex_grow_1())
                    .children(rarity.map(|rarity| rarity.mt(px(2.)).flex_grow_1())),
            )
        } else {
            row.items_center()
                .child(name.flex_1().min_w_0())
                .children(rarity.map(|rarity| rarity.flex_none()))
        }
    }

    /// Goes behind the achievement that the person found.
    fn mark(&self, one: &Missing, cx: &Context<Self>) -> Div {
        let mut color = Colors::of(cx).brand;
        color.a = 0.26;
        div()
            .debug_selector(|| format!("marked-{}", one.store_id))
            .absolute()
            .inset_0()
            .left(px(-10.))
            .right(px(-10.))
            // Up to the end of the line of the row.
            .bottom(px(-1.))
            .bg(color)
    }

    fn secret_button(&self, one: &Missing, colors: &Colors, cx: &Context<Self>) -> Div {
        let name = one.name.clone();
        let label = self.texts.get(TextId::AchievementSecretLabel { name });
        let id = one.store_id.clone();
        let button = div()
            .id("secret")
            .debug_selector(|| format!("secret-{id}"))
            .role(Role::Button)
            .aria_label(label)
            .when_some(
                self.handles.get(&Stop::Secret(id.clone())),
                |button, handle| button.track_focus(handle),
            )
            .py(px(4.))
            .rounded(px(3.))
            .text_color(colors.progress)
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|button| button.underline())
            .focus_visible(|button| button.shadow(ring(colors.background, colors.text)))
            .on_click(cx.listener(move |view, _, window, cx| view.reveal(&id, window, cx)))
            .child(self.texts.get(TextId::AchievementSecret));
        div().flex().child(button)
    }

    /// It keeps the focus that its button had, but Tab does not stop here.
    fn revealed_secret(&self, one: &Missing, text: String) -> Stateful<Div> {
        div()
            .id("revealed")
            .role(Role::Label)
            .aria_label(text.clone())
            .when_some(
                self.handles.get(&Stop::Secret(one.store_id.clone())),
                |text, handle| text.track_focus(handle),
            )
            .child(text)
    }

    fn icon(&self, path: Option<String>, side: f32, cx: &Context<Self>) -> Div {
        let picture = self.picture(Kind::Icon, path);
        let shown = |picture: Picture| self.images.read(cx).get(&picture);
        let shown = picture.map_or(Shown::Nothing, shown);
        icon_of(shown, side, false, &Colors::of(cx))
    }

    /// One of the achievements that the person has, only with its icon.
    fn small_icon(&self, place: usize, cx: &Context<Self>) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let one = &self.detail.as_ref().expect("it has achievements").unlocked[place];
        let is_chosen = self.chosen_place() == Some(place);
        let handle = self.handles.get(&Stop::Unlocked).filter(|_| is_chosen);
        let outline = div()
            .absolute()
            .inset(px(-4.))
            .rounded(px(9.))
            .border_3()
            .border_color(colors.brand);
        div()
            .id(SharedString::from(format!("unlocked-{}", one.store_id)))
            .debug_selector(|| format!("unlocked-{}", one.store_id))
            .role(Role::Button)
            .aria_label(one.name.clone())
            .aria_toggled(if is_chosen {
                Toggled::True
            } else {
                Toggled::False
            })
            .relative()
            .flex_none()
            .rounded(px(9.))
            .cursor_pointer()
            .when_some(handle, |icon, handle| {
                icon.track_focus(handle).focus_visible(|icon| {
                    // It goes around the outline.
                    icon.shadow(vec![around(colors.text, 8.), around(colors.background, 6.)])
                })
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                view.choose(place);
                cx.notify();
                if let Some(handle) = view.handles.get(&Stop::Unlocked) {
                    window.focus(handle, cx);
                }
            }))
            .child(self.icon(one.icon.clone(), SMALL_ICON, cx))
            .when(is_chosen, |icon| icon.child(outline))
    }

    /// The achievement that is seen in full, among the ones that the person has.
    fn chosen_card(&self, cx: &Context<Self>) -> Option<Div> {
        let colors = Colors::of(cx);
        let one = self.chosen()?;
        let name = div().child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(one.name.clone()),
        );
        let description = one.description.clone().map(|text| {
            div()
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(text)
        });
        let when = self.when_unlocked(one);
        let when = when.map(|(date, time)| div().text_size(px(14.)).child(date).child(time));
        let text = div().flex_1().min_w_0();
        let card = div()
            .w_full()
            .min_h(px(78.))
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(8.))
            .bg(colors.panel)
            .child(self.icon(one.icon.clone(), ICON, cx));
        let name = name.children(description);
        Some(if self.is_narrow() {
            let when = when.map(|when| when.mt(px(2.)).flex().flex_wrap().gap_x(px(6.)));
            card.child(text.child(name).children(when))
        } else {
            card.child(text.child(name))
                .children(when.map(|when| when.flex_none().text_right()))
        })
    }

    fn chosen(&self) -> Option<&Unlocked> {
        self.detail.as_ref()?.unlocked.get(self.chosen_place()?)
    }

    /// The date and the time, as the person says them.
    fn when_unlocked(&self, one: &Unlocked) -> Option<(String, String)> {
        let at = completoad_core::moment::Moment::new(one.at?, &self.zone)?;
        let date = self.texts.get(TextId::Date { at });
        Some((date, self.texts.get(TextId::TimeOfDay { at })))
    }

    /// What does not move with the list: the bar to jump, and the achievement that is seen in full
    /// once its place goes above.
    fn fixed(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let first = self.list.logical_scroll_top().item_ix;
        // Where something goes if it cannot go above a height, or `None` if it is still below.
        let place_of = |view: &Self, row: &Row, inside: Pixels, highest: Pixels| {
            let row = view.place_of(row)?;
            let top = match view.list.bounds_for_item(row) {
                Some(row) => (row.top() + inside).max(bounds.top() + highest),
                None if row < first => bounds.top() + highest,
                None => return None,
            };
            (top < bounds.bottom()).then_some(top)
        };
        let mut fixed = Vec::new();
        let mut put = |element: Stateful<Div>, at: Point<Pixels>, width: Pixels, cx: &mut _| {
            let mut element = element.into_any_element();
            let space = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
            let size = element.layout_as_root(space, window, cx);
            element.prepaint_at(at, window, cx);
            fixed.push(element);
            size.height
        };

        let jump = place_of(self, &Row::Jump, px(0.), px(0.));
        let highest = if jump.is_some() { JUMP } else { px(0.) };
        if let Some(top) = place_of(self, &Row::Chosen, ABOVE_CHOSEN, highest)
            && let Some(card) = self.chosen_card(cx)
        {
            let one = self.chosen();
            let when = one.and_then(|one| self.when_unlocked(one));
            let said = one.map(|one| {
                let when = when.map(|(date, time)| format!("{date}, {time}"));
                let said = [Some(one.name.clone()), one.description.clone(), when];
                said.into_iter().flatten().collect::<Vec<_>>().join(", ")
            });
            let background = Colors::of(cx).background;
            let card = card
                .id("chosen")
                .debug_selector(|| "chosen".to_owned())
                .role(Role::Label)
                .aria_label(said.unwrap_or_default())
                // The wheel still moves the list that is under it.
                .block_mouse_except_scroll()
                // The icons go under it.
                .shadow(vec![around(background, 6.)]);
            let at = point(bounds.left() + px(SIDE), top);
            self.chosen_height = put(card, at, bounds.size.width - px(2. * SIDE), cx);
        }
        if let Some(top) = jump {
            let at = point(bounds.left(), top);
            let bar = self.jump_bar(bounds, cx);
            put(bar, at, bounds.size.width, cx);
        }
        fixed
    }

    /// Whether the person is looking at the achievements that they have.
    fn is_in_unlocked(&self, bounds: Bounds<Pixels>) -> bool {
        const CLOSE: Pixels = px(90.);
        let Some(row) = self.place_of(&Row::UnlockedTitle) else {
            return false;
        };
        let space = px(self.space_above(&Row::UnlockedTitle));
        let is_close = match self.list.bounds_for_item(row) {
            Some(row) => row.top() + space < bounds.top() + CLOSE,
            None => row < self.list.logical_scroll_top().item_ix,
        };
        // A short section never gets to the top.
        is_close || self.list.is_scrolled_to_end() == Some(true)
    }

    fn jump_bar(&self, bounds: Bounds<Pixels>, cx: &Context<Self>) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let detail = self.detail.as_ref();
        let missing = detail.map_or(0, |detail| detail.missing.len() as u32);
        let in_unlocked = self.is_in_unlocked(bounds);
        let button = |stop: Stop, id: &'static str, label: TextId, count: u32, to: Row| {
            let is_current = in_unlocked == (stop == Stop::ToUnlocked);
            let (label, count) = (self.texts.get(label), self.texts.number(count));
            div()
                .id(id)
                .debug_selector(|| id.to_owned())
                .role(Role::Button)
                .aria_label(format!("{label} {count}"))
                .aria_toggled(if is_current {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .when_some(self.handles.get(&stop), |button, handle| {
                    button.track_focus(handle)
                })
                .flex()
                .items_baseline()
                .px(px(11.))
                .py(px(5.))
                .rounded(px(6.))
                .cursor_pointer()
                .map(|button| {
                    if is_current {
                        button
                            .bg(colors.panel)
                            .text_color(colors.text)
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        button
                            .text_color(colors.muted)
                            .font_weight(FontWeight::MEDIUM)
                            .hover(|button| button.text_color(colors.text))
                    }
                })
                .focus_visible(|button| button.shadow(ring(colors.background, colors.text)))
                .on_click(cx.listener(move |view, _, _, cx| view.jump(&to, cx)))
                .child(label)
                .child(
                    div()
                        .ml(px(6.))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::NORMAL)
                        .child(count),
                )
        };
        div()
            .id("jump")
            .debug_selector(|| "jump".to_owned())
            .block_mouse_except_scroll()
            .w_full()
            .h(JUMP)
            .flex()
            .items_start()
            .gap(px(4.))
            .px(px(SIDE))
            .pt(px(6.))
            .bg(colors.background)
            .child(button(
                Stop::ToMissing,
                "jump-missing",
                TextId::DetailMissing { count: missing },
                missing,
                Row::MissingTitle,
            ))
            .child(button(
                Stop::ToUnlocked,
                "jump-unlocked",
                TextId::DetailObtained,
                self.unlocked() as u32,
                Row::UnlockedTitle,
            ))
    }

    /// The cover, as tall as the window.
    fn big_cover(&self, width: f32, cx: &Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let detail = self.detail.as_ref();
        let note = detail.map_or(self.game.note, |detail| detail.note);
        let left = note == Some(Note::LeftLibrary);
        let name = detail.map_or(&self.game.name, |detail| &detail.name);
        div()
            .flex_none()
            .h_full()
            .w(px(width))
            .when(left, |cover| cover.opacity(0.42))
            .map(|cover| match self.shown_cover(cx) {
                Shown::Image(image) => cover.child(
                    img(image)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .grayscale(left),
                ),
                Shown::NotYet => cover.bg(colors.line),
                Shown::Nothing => {
                    cover.child(no_cover(name, &self.game.store_id, width, left).rounded(px(0.)))
                }
            })
    }
}

/// The icon of an achievement, or a trophy if it has none.
pub fn icon_of(shown: Shown, side: f32, gray: bool, colors: &Colors) -> Div {
    let color = |color: Rgba| {
        let color = Hsla::from(color);
        if gray { color.grayscale() } else { color }
    };
    let icon = div().flex_none().size(px(side)).rounded(px(5.));
    match shown {
        Shown::Image(image) => icon.child(
            img(image)
                .size_full()
                .rounded(px(5.))
                .object_fit(ObjectFit::Cover)
                .grayscale(gray),
        ),
        Shown::NotYet => icon.bg(color(colors.panel)),
        Shown::Nothing => {
            let trophy = brand::icon(Icon::Trophy, colors.muted).text_color(color(colors.muted));
            icon.bg(color(colors.panel))
                .flex()
                .items_center()
                .justify_center()
                .child(trophy.size(px(side * 0.54)))
        }
    }
}

/// About how many lines a text of the descriptions takes.
fn lines(text: &str, width: f32) -> f32 {
    (text.chars().count() as f32 * 7. / width).ceil().max(1.)
}

impl Render for DetailView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_size = window.viewport_size();
        let space = f32::from(window_size.width - menu_width(cx));
        let cover = (f32::from(window_size.height) / 1.5).min(space * WIDEST_COVER);
        self.fit((space - cover - 2. * SIDE).max(1.), cx);
        self.keep_focused(window);
        let near = self.images_near(window, cx);
        self.images.update(cx, |images, cx| {
            images.show(Place::Detail, near, window, cx)
        });

        let list = list(
            self.list.clone(),
            cx.processor(|view, index, _, cx| view.row(index, cx)),
        );
        let fixed = canvas(
            cx.processor(|view, bounds, window, cx| {
                let fixed = view.fixed(bounds, window, cx);
                view.correct_aim(window, cx);
                fixed
            }),
            |_, fixed, window, cx| {
                for mut element in fixed {
                    element.paint(window, cx);
                }
            },
        );
        let everything = div()
            .flex_1()
            .min_w_0()
            .mt(title_bar::HEIGHT)
            .relative()
            .overflow_hidden()
            .child(div().track_focus(&self.edges.before))
            .child(list.size_full())
            .child(fixed.absolute().inset_0())
            .child(div().track_focus(&self.edges.after))
            .when(self.is_new_width, |list| {
                // After the list and before the bar.
                let estimate = cx.processor(|view, _, _, _| view.estimate_again());
                list.child(canvas(estimate, |_, _, _, _| {}).absolute())
            })
            .child(scrollbar(&self.list, &self.grab, Colors::of(cx).line));
        div()
            .size_full()
            .flex()
            .child(self.big_cover(cover, cx))
            .child(everything)
    }
}
