//! A field to write one line of text, or a secret that it does not show.
//!
//! Based on `crates/gpui/examples/input.rs` of GPUI, and changed since. Copyright 2022 - 2025 Zed
//! Industries, Inc., under the Apache License 2.0, which is in `crates/app/LICENSE-APACHE`.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, ClipboardKind, ContentMask, Context, CursorStyle, Div, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, InspectorElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Role, ShapedLine, SharedString, Stateful, Style,
    TextAlign, TextRun, UTF16Selection, Window, actions, div, fill, point, prelude::FluentBuilder,
    prelude::*, px, relative, size,
};

use crate::{colors::Colors, home::ring};

actions!(
    text_field,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Start,
        End,
        SelectLeft,
        SelectRight,
        SelectStart,
        SelectEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        /// The person pressed Enter. The field leaves it to whatever is around it.
        Submit,
    ]
);

const KEY_CONTEXT: &str = "TextField";

/// What a secret shows instead of each character.
const DOT: char = '•';

const CURSOR_WIDTH: Pixels = px(2.);

/// The key that goes with a letter for the usual shortcuts.
macro_rules! shortcut {
    ($letter:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $letter)
        } else {
            concat!("ctrl-", $letter)
        }
    };
}

pub(crate) use shortcut;

pub fn key_bindings() -> impl IntoIterator<Item = KeyBinding> {
    let context = Some(KEY_CONTEXT);
    [
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("home", Start, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("shift-home", SelectStart, context),
        KeyBinding::new("shift-end", SelectEnd, context),
        KeyBinding::new(shortcut!("a"), SelectAll, context),
        KeyBinding::new(shortcut!("c"), Copy, context),
        KeyBinding::new(shortcut!("x"), Cut, context),
        KeyBinding::new(shortcut!("v"), Paste, context),
        KeyBinding::new("enter", Submit, context),
    ]
}

pub struct TextField {
    focus_handle: FocusHandle,
    /// What a screen reader calls it.
    label: SharedString,
    text: String,
    /// What it shows while it is empty.
    hint: Option<SharedString>,
    height: Pixels,
    /// Whether it goes on a panel, where the focus is a ring around it.
    on_panel: bool,
    /// Shows dots, and does not let anyone copy it.
    secret: bool,
    enabled: bool,
    invalid: bool,
    /// In bytes of `text`, like every other range here.
    selection: Range<usize>,
    /// Whether the cursor is at the start of the selection.
    reversed: bool,
    /// What an input method is still writing.
    marked: Option<Range<usize>>,
    left_behind: Option<LeftBehind>,
    selecting: bool,
    painted: Option<Painted>,
}

/// What an input method was writing when the person moved the cursor. For the field it is over, but
/// Windows goes on until it is asked to stop, and then says all of it once more. On the other
/// systems GPUI ends it before a click arrives, so this is not needed.
struct LeftBehind {
    /// What the system has not said for the last time. Empty once it has.
    text: String,
    /// Whether a frame has asked the system to stop. What it says next is the end of this.
    is_ending: bool,
}

/// The person changed the text.
pub struct Edited;

impl EventEmitter<Edited> for TextField {}

/// Where the text was in the last frame.
struct Painted {
    line: ShapedLine,
    bounds: Bounds<Pixels>,
    /// How much of the start is hidden, when the text does not fit.
    scroll: Pixels,
}

impl TextField {
    pub fn new(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            label: label.into(),
            text: String::new(),
            hint: None,
            height: px(40.),
            on_panel: false,
            secret: false,
            enabled: true,
            invalid: false,
            selection: 0..0,
            reversed: false,
            marked: None,
            left_behind: None,
            selecting: false,
            painted: None,
        }
    }

    pub fn secret(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            secret: true,
            ..Self::new(label, cx)
        }
    }

    /// A shorter one, that says what goes in it.
    pub fn in_settings(self, hint: impl Into<SharedString>) -> Self {
        Self {
            hint: Some(hint.into()),
            height: px(34.),
            on_panel: true,
            ..self
        }
    }

    /// The one of the search, which is drawn with [`Self::with_results`].
    pub fn in_search(hint: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let hint = hint.into();
        Self {
            hint: Some(hint.clone()),
            ..Self::new(hint, cx)
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.text = text.into();
        self.marked = None;
        self.selection = self.text.len()..self.text.len();
        cx.notify();
    }

    /// While it is not enabled, it shows its text and nothing changes it.
    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.enabled = enabled;
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        self.invalid = invalid;
        cx.notify();
    }

    fn shown(&self) -> SharedString {
        if self.secret {
            self.text.chars().map(|_| DOT).collect::<String>().into()
        } else {
            self.text.clone().into()
        }
    }

    /// Turns a position in the text into one in what it shows.
    fn to_shown(&self, position: usize) -> usize {
        if self.secret {
            self.text[..position].chars().count() * DOT.len_utf8()
        } else {
            position
        }
    }

    fn shown_to_text(&self, position: usize) -> usize {
        if self.secret {
            let dots = position / DOT.len_utf8();
            self.text
                .char_indices()
                .nth(dots)
                .map_or(self.text.len(), |(index, _)| index)
        } else {
            // A click can arrive before the text that changed is drawn.
            self.text.floor_char_boundary(position)
        }
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn before(&self, position: usize) -> usize {
        self.text[..position]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn after(&self, position: usize) -> usize {
        self.text[position..]
            .chars()
            .next()
            .map_or(position, |next| position + next.len_utf8())
    }

    fn move_to(&mut self, position: usize, window: &Window, cx: &mut Context<Self>) {
        self.leave_marked();
        self.selection = position..position;
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    /// Moves the cursor and leaves the other end of the selection where it is.
    fn select_to(&mut self, position: usize, window: &Window, cx: &mut Context<Self>) {
        self.leave_marked();
        self.extend_to(position, window, cx);
    }

    /// Leaves what an input method was writing where it is, as it is.
    fn leave_marked(&mut self) {
        if let Some(marked) = self.marked.take() {
            self.left_behind = Some(LeftBehind {
                text: self.text[marked].to_owned(),
                is_ending: false,
            });
        }
    }

    /// The same as [`Self::select_to`], but what an input method was writing is not over.
    fn extend_to(&mut self, position: usize, window: &Window, cx: &mut Context<Self>) {
        let fixed = if self.reversed {
            self.selection.end
        } else {
            self.selection.start
        };
        self.reversed = position < fixed;
        self.selection = position.min(fixed)..position.max(fixed);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_selection(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.write(None, text, window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let position = if self.selection.is_empty() {
            self.before(self.selection.start)
        } else {
            self.selection.start
        };
        self.move_to(position, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let position = if self.selection.is_empty() {
            self.after(self.selection.end)
        } else {
            self.selection.end
        };
        self.move_to(position, window, cx);
    }

    fn start(&mut self, _: &Start, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.text.len(), window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.before(self.cursor()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.after(self.cursor()), window, cx);
    }

    fn select_start(&mut self, _: &SelectStart, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.text.len(), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.text.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.extend_to(self.before(self.cursor()), window, cx);
        }
        self.replace_selection("", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.extend_to(self.after(self.cursor()), window, cx);
        }
        self.replace_selection("", window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.copy_selection(cx) {
            self.replace_selection("", window, cx);
        }
    }

    /// Whether there was something that could be copied.
    fn copy_selection(&self, cx: &mut Context<Self>) -> bool {
        if self.secret || self.selection.is_empty() {
            return false;
        }
        let text = self.text[self.selection.clone()].to_owned();
        cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
        true
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let copied = cx.read_clipboard(ClipboardKind::Standard);
        if let Some(text) = copied.and_then(|item| item.text()) {
            // It only has one line.
            self.replace_selection(&text.replace(['\r', '\n'], ""), window, cx);
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selecting = true;
        let position = self.position_at(event.position);
        if event.modifiers.shift {
            self.select_to(position, window, cx);
        } else {
            self.move_to(position, window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting {
            self.select_to(self.position_at(event.position), window, cx);
        }
    }

    fn position_at(&self, point: Point<Pixels>) -> usize {
        self.painted.as_ref().map_or(0, |painted| {
            let x = point.x - painted.bounds.left() + painted.scroll;
            self.shown_to_text(painted.line.closest_index_for_x(x))
        })
    }

    /// Writes in a place, or else where an input method was writing, or else in the selection.
    fn write(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selection.clone());
        self.text.replace_range(range.clone(), text);
        let end = range.start + text.len();
        self.marked = None;
        self.selection = end..end;
        self.reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Edited);
        cx.notify();
    }

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let position = |end: usize| self.text[..end].encode_utf16().count();
        position(range.start)..position(range.end)
    }

    fn utf16_to_text(&self, range: &Range<usize>) -> Range<usize> {
        let position = |end: usize| {
            let mut units = 0;
            self.text
                .char_indices()
                .find(|(_, next)| {
                    let found = units >= end;
                    units += next.len_utf16();
                    found
                })
                .map_or(self.text.len(), |(index, _)| index)
        };
        position(range.start)..position(range.end)
    }
}

/// How the system writes in the field: the keyboard, an input method or a list of emoji.
impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.secret {
            return None;
        }
        let range = self.utf16_to_text(&range);
        actual.replace(self.to_utf16(&range));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_utf16(&self.selection),
            reversed: self.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut text = text;
        if range.is_none()
            && let Some(left) = &mut self.left_behind
        {
            let new = match text.strip_prefix(&*left.text) {
                Some(new) => new,
                // It can say it in another way, such as "nihao" for "ni'hao", or leave it out.
                None if left.is_ending => "",
                None if text.is_empty() => return,
                None => text,
            };
            left.text.clear();
            if new.is_empty() {
                return;
            }
            text = new;
        }
        let range = range.map(|range| self.utf16_to_text(&range));
        self.write(range, text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if range.is_none() && self.left_behind.is_some() {
            // It will say all of it once more when it ends.
            return;
        }
        let range = range.map(|range| self.utf16_to_text(&range));
        self.write(range, text, window, cx);
        let end = self.selection.end;
        let start = end - text.len();
        if !text.is_empty() {
            self.marked = Some(start..end);
        }
        if let Some(selected) = selected {
            // It is relative to the new text.
            let before = self.to_utf16(&(0..start)).end;
            let selected = self.utf16_to_text(&(before + selected.start..before + selected.end));
            self.selection = selected.start.min(end)..selected.end.min(end);
        }
    }

    /// Windows ends what it is writing when this says no after a frame.
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.left_behind.is_none()
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let painted = self.painted.as_ref()?;
        let range = self.utf16_to_text(&range);
        let x = |position| {
            let x = painted.line.x_for_index(self.to_shown(position));
            bounds.left() + x - painted.scroll
        };
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.to_utf16(&(0..self.position_at(point))).end)
    }
}

/// The text itself, with its cursor or its selection.
struct Line {
    field: Entity<TextField>,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Option<Painted>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Painted> {
        let field = self.field.read(cx);
        let text = field.shown();
        let style = window.text_style();
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(text, size, &[run], None);

        // It hides as little as it can, and never the cursor.
        let cursor = line.x_for_index(field.to_shown(field.cursor()));
        let hidden = (line.width() + CURSOR_WIDTH - bounds.size.width).max(px(0.));
        let scroll = field
            .painted
            .as_ref()
            .map_or(px(0.), |painted| painted.scroll)
            .max(cursor + CURSOR_WIDTH - bounds.size.width)
            .min(cursor)
            .min(hidden);
        Some(Painted {
            line,
            bounds,
            scroll,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        painted: &mut Option<Painted>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(painted) = painted.take() else {
            return;
        };
        let field = self.field.read(cx);
        let focus_handle = field.focus_handle.clone();
        let editing = field.enabled && focus_handle.is_focused(window);
        let selection = field.to_shown(field.selection.start)..field.to_shown(field.selection.end);
        if field.enabled {
            let handler = ElementInputHandler::new(bounds, self.field.clone());
            window.handle_input(&focus_handle, handler, cx);
        }

        let colors = Colors::of(cx);
        let origin = point(bounds.left() - painted.scroll, bounds.top());
        let x = |index| origin.x + painted.line.x_for_index(index);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if editing && !selection.is_empty() {
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(x(selection.start), bounds.top()),
                        point(x(selection.end), bounds.bottom()),
                    ),
                    colors.line,
                ));
            }
            let height = window.line_height();
            if let Err(error) =
                painted
                    .line
                    .paint(origin, height, TextAlign::Left, None, window, cx)
            {
                eprintln!("Could not draw a text field: {error:#}");
            }
            if editing && selection.is_empty() {
                let cursor = size(CURSOR_WIDTH, bounds.size.height);
                window.paint_quad(fill(
                    Bounds::new(point(x(selection.end), bounds.top()), cursor),
                    colors.text,
                ));
            }
        });
        self.field.update(cx, |field, _| {
            field.painted = Some(painted);
            field.left_behind = match field.left_behind.take() {
                Some(left) if !left.is_ending => {
                    // The next one says that it accepts text again.
                    window.request_animation_frame();
                    Some(LeftBehind {
                        is_ending: true,
                        ..left
                    })
                }
                _ => None,
            };
        });
    }
}

impl TextField {
    /// What the keyboard and a screen reader know about it.
    fn keys(&self, role: Role, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("text-field")
            .role(role)
            .aria_label(self.label.clone())
            .aria_value(self.shown())
            .when_some(self.hint.clone(), |field, hint| {
                field.aria_placeholder(hint)
            })
            .aria_disabled(!self.enabled)
            .when(self.enabled, |field| {
                field
                    .key_context(KEY_CONTEXT)
                    .track_focus(&self.focus_handle)
                    .on_action(cx.listener(Self::backspace))
                    .on_action(cx.listener(Self::delete))
                    .on_action(cx.listener(Self::left))
                    .on_action(cx.listener(Self::right))
                    .on_action(cx.listener(Self::start))
                    .on_action(cx.listener(Self::end))
                    .on_action(cx.listener(Self::select_left))
                    .on_action(cx.listener(Self::select_right))
                    .on_action(cx.listener(Self::select_start))
                    .on_action(cx.listener(Self::select_end))
                    .on_action(cx.listener(Self::select_all))
                    .on_action(cx.listener(Self::copy))
                    .on_action(cx.listener(Self::cut))
                    .on_action(cx.listener(Self::paste))
            })
    }

    /// Puts the text in a box, where the mouse moves the cursor.
    fn write_in<E: InteractiveElement + ParentElement + Styled + FluentBuilder>(
        &self,
        place: E,
        cx: &mut Context<Self>,
    ) -> E {
        let colors = Colors::of(cx);
        let hint = self.hint.clone().filter(|_| self.text.is_empty());
        place
            .flex()
            .items_center()
            .w_full()
            .relative()
            .children(hint.map(|hint| {
                div()
                    .absolute()
                    .pl(px(1.))
                    .text_color(colors.muted)
                    .child(hint)
            }))
            .child(Line { field: cx.entity() })
            .when(!self.enabled, |field| field.text_color(colors.muted))
            .when(self.enabled, |field| {
                field
                    .cursor(CursorStyle::IBeam)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
            })
    }

    /// The field of the search, and what it finds below. A screen reader only says which one is
    /// chosen if it is inside of what has the focus.
    pub fn with_results(
        &self,
        results: Option<impl IntoElement>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let line = if self.text.is_empty() {
            gpui::rgba(0)
        } else {
            Colors::of(cx).line
        };
        let field = div()
            .h(px(58.))
            .px(px(20.))
            .border_b_1()
            .border_color(line)
            .text_size(px(18.));
        let field = self.write_in(field, cx);
        self.keys(Role::EditableComboBox, cx)
            .aria_expanded(results.is_some())
            .child(field)
            .children(results)
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(cx);
        let is_focused = self.enabled && self.focus_handle.is_focused(window);
        let border = if self.on_panel {
            colors.line
        } else if self.invalid {
            colors.error
        } else if is_focused {
            colors.text
        } else {
            colors.line
        };
        let role = if self.secret {
            Role::PasswordInput
        } else {
            Role::TextInput
        };
        self.write_in(self.keys(role, cx), cx)
            .h(self.height)
            .px(px(12.))
            .border_1()
            .border_color(border)
            .rounded(px(6.))
            .bg(colors.background)
            .when(self.on_panel && is_focused, |field| {
                field.shadow(ring(colors.panel, colors.text))
            })
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowAppearance};

    use super::*;

    fn field(secret: bool, cx: &mut TestAppContext) -> (Entity<TextField>, VisualTestContext) {
        cx.update(|cx| {
            cx.bind_keys(key_bindings());
            cx.set_global(Colors::for_appearance(WindowAppearance::Light));
        });
        let (field, mut cx) = cx.add_window_view(|_, cx| {
            if secret {
                TextField::secret("Key", cx)
            } else {
                TextField::new("Link", cx)
            }
        });
        cx.update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        cx.run_until_parked_with_frame();
        (field, cx)
    }

    fn press(cx: &mut VisualTestContext, letter: &str) {
        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        cx.simulate_keystrokes(&format!("{modifier}-{letter}"));
    }

    fn text(field: &Entity<TextField>, cx: &VisualTestContext) -> String {
        field.read_with(cx, |field, _| field.text().to_owned())
    }

    fn copy_to_clipboard(cx: &mut VisualTestContext, text: &str) {
        let item = ClipboardItem::new_string(text.to_owned());
        cx.update(|_, cx| cx.write_clipboard(ClipboardKind::Standard, item));
    }

    fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.update(|_, cx| cx.read_clipboard(ClipboardKind::Standard))
            .and_then(|item| item.text())
    }

    #[gpui::test]
    fn it_writes_deletes_and_moves(cx: &mut TestAppContext) {
        let (field, mut cx) = field(false, cx);
        cx.simulate_input("añb🐸c");
        cx.simulate_keystrokes("left backspace");
        assert_eq!(text(&field, &cx), "añbc");
        cx.simulate_keystrokes("home delete");
        assert_eq!(text(&field, &cx), "ñbc");
        cx.simulate_keystrokes("right");
        cx.simulate_input("x");
        assert_eq!(text(&field, &cx), "ñxbc");
        cx.simulate_keystrokes("home backspace left end delete right");
        assert_eq!(
            text(&field, &cx),
            "ñxbc",
            "there is nothing to delete there"
        );
    }

    #[gpui::test]
    fn what_is_selected_is_replaced(cx: &mut TestAppContext) {
        let (field, mut cx) = field(false, cx);
        cx.simulate_input("abcd");
        cx.simulate_keystrokes("shift-left shift-left shift-left shift-right");
        cx.simulate_input("x");
        assert_eq!(text(&field, &cx), "abx");
        cx.simulate_keystrokes("shift-home");
        cx.simulate_input("y");
        assert_eq!(text(&field, &cx), "y");
        cx.simulate_input("z");
        cx.simulate_keystrokes("home shift-end delete");
        assert_eq!(text(&field, &cx), "");
        cx.simulate_input("abc");
        press(&mut cx, "a");
        cx.simulate_input("d");
        assert_eq!(text(&field, &cx), "d");
    }

    #[gpui::test]
    fn it_copies_cuts_and_pastes_one_line(cx: &mut TestAppContext) {
        let (field, mut cx) = field(false, cx);
        copy_to_clipboard(&mut cx, "one\r\ntwo\n");
        press(&mut cx, "v");
        assert_eq!(text(&field, &cx), "onetwo");

        cx.simulate_keystrokes("shift-left shift-left shift-left");
        press(&mut cx, "c");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("two"));
        assert_eq!(text(&field, &cx), "onetwo");
        press(&mut cx, "a");
        press(&mut cx, "x");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("onetwo"));
        assert_eq!(text(&field, &cx), "");
    }

    #[gpui::test]
    fn a_secret_shows_dots_and_cannot_be_copied_or_cut(cx: &mut TestAppContext) {
        let (field, mut cx) = field(true, cx);
        copy_to_clipboard(&mut cx, "señal");
        press(&mut cx, "v");
        assert_eq!(text(&field, &cx), "señal");
        field.read_with(&cx, |field, _| assert_eq!(field.shown(), "•••••"));

        copy_to_clipboard(&mut cx, "something else");
        press(&mut cx, "a");
        press(&mut cx, "c");
        press(&mut cx, "x");
        assert_eq!(clipboard(&mut cx).as_deref(), Some("something else"));
        assert_eq!(text(&field, &cx), "señal");

        let read = field.update_in(&mut cx, |field, window, cx| {
            field.text_for_range(0..5, &mut None, window, cx)
        });
        assert_eq!(read, None, "nothing else reads it");
    }

    #[gpui::test]
    fn a_click_moves_the_cursor(cx: &mut TestAppContext) {
        for secret in [false, true] {
            let (field, mut cx) = field(secret, cx);
            cx.simulate_input("ñandú");
            cx.run_until_parked_with_frame();
            let at = |field: &TextField, position: usize| {
                let painted = field.painted.as_ref().expect("the field was painted");
                let x = painted.line.x_for_index(field.to_shown(position));
                painted.bounds.origin + point(x, px(5.))
            };

            // After the first two letters, one of which takes two bytes, and after the fourth.
            let (start, end) = field.read_with(&cx, |field, _| (at(field, 3), at(field, 5)));
            cx.simulate_click(start, Modifiers::default());
            cx.simulate_input("x");
            assert_eq!(text(&field, &cx), "ñaxndú");

            cx.simulate_keystrokes("backspace");
            cx.run_until_parked_with_frame();
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
            cx.simulate_keystrokes("delete");
            assert_eq!(text(&field, &cx), "ñaú");
        }
    }

    #[gpui::test]
    fn a_click_before_the_new_text_is_drawn_stays_inside_it(cx: &mut TestAppContext) {
        for (new, expected) in [("", "x"), ("éé", "éxé")] {
            let (field, mut cx) = field(false, cx);
            cx.simulate_input("abc");
            cx.run_until_parked_with_frame();
            field.update_in(&mut cx, |field, window, cx| {
                let painted = field.painted.as_ref().expect("the field was painted");
                let position = painted.bounds.origin + point(painted.line.width(), px(5.));
                field.set_text(new, cx);
                let click = MouseDownEvent {
                    position,
                    ..MouseDownEvent::default()
                };
                field.on_mouse_down(&click, window, cx);
                field.replace_selection("x", window, cx);
                assert_eq!(field.text(), expected);
            });
        }
    }

    #[gpui::test]
    fn the_cursor_is_always_in_view(cx: &mut TestAppContext) {
        let (field, mut cx) = field(false, cx);
        let in_view = |cx: &mut VisualTestContext| {
            cx.run_until_parked_with_frame();
            field.read_with(cx, |field, _| {
                let painted = field.painted.as_ref().expect("the field was painted");
                let x = painted.line.x_for_index(field.cursor()) - painted.scroll;
                assert!(x >= px(0.) && x < painted.bounds.size.width, "{x:?}");
                painted.scroll
            })
        };
        cx.simulate_input(&"long".repeat(500));
        assert!(in_view(&mut cx) > px(0.));
        cx.simulate_keystrokes("home");
        assert_eq!(in_view(&mut cx), px(0.));
        cx.simulate_keystrokes("end");
        assert!(in_view(&mut cx) > px(0.));
        press(&mut cx, "a");
        cx.simulate_keystrokes("delete");
        assert_eq!(in_view(&mut cx), px(0.));
    }

    #[gpui::test]
    fn an_input_method_writes_before_it_decides(cx: &mut TestAppContext) {
        let (field, mut cx) = field(false, cx);
        cx.simulate_input("a🐸z");
        cx.simulate_keystrokes("left");
        field.update_in(&mut cx, |field, window, cx| {
            field.replace_and_mark_text_in_range(None, "か", Some(1..1), window, cx);
            assert_eq!(field.text(), "a🐸かz");
            assert_eq!(field.marked_text_range(window, cx), Some(3..4));
            let selected = field.selected_text_range(false, window, cx).unwrap();
            assert_eq!(selected.range, 4..4);

            field.replace_text_in_range(None, "蚊", window, cx);
            assert_eq!(field.text(), "a🐸蚊z");
            assert_eq!(field.marked_text_range(window, cx), None);
        });
    }

    /// A field where an input method is writing "か" between "a" and "z", and where the places before
    /// and after the "a" are.
    fn writing_in_the_middle(
        cx: &mut TestAppContext,
    ) -> (Entity<TextField>, VisualTestContext, [Point<Pixels>; 2]) {
        let (field, mut cx) = field(false, cx);
        cx.simulate_input("az");
        cx.simulate_keystrokes("left");
        field.update_in(&mut cx, |field, window, cx| {
            field.replace_and_mark_text_in_range(None, "か", Some(1..1), window, cx);
        });
        cx.run_until_parked_with_frame();
        let places = field.read_with(&cx, |field, _| {
            let painted = field.painted.as_ref().expect("the field was painted");
            [0, 1].map(|position| {
                painted.bounds.origin + point(painted.line.x_for_index(position), px(5.))
            })
        });
        (field, cx, places)
    }

    /// Something that moves the cursor while an input method writes.
    #[derive(Clone, Copy, Debug)]
    enum Moves {
        Click,
        Drag,
        ShiftClick,
        Key(&'static str),
    }

    impl Moves {
        fn all() -> [(Self, &'static str); 7] {
            // What there is after writing "x".
            [
                (Self::Click, "xaかz"),
                (Self::Drag, "xかz"),
                (Self::ShiftClick, "xz"),
                (Self::Key("left"), "axかz"),
                (Self::Key("home"), "xaかz"),
                (Self::Key("end"), "aかzx"),
                (Self::Key("shift-left"), "axz"),
            ]
        }

        /// Up to when it moves the cursor for the first time.
        fn start(self, [start, _]: [Point<Pixels>; 2], cx: &mut VisualTestContext) {
            let modifiers = match self {
                Self::Key(key) => return cx.simulate_keystrokes(key),
                Self::ShiftClick => Modifiers::shift(),
                Self::Click | Self::Drag => Modifiers::default(),
            };
            cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        }

        fn finish(self, [start, after_a]: [Point<Pixels>; 2], cx: &mut VisualTestContext) {
            let end = match self {
                Self::Key(_) => return,
                Self::Click | Self::ShiftClick => start,
                Self::Drag => after_a,
            };
            cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        }
    }

    /// What the system says while it ends what it was writing. It always says all of it.
    #[derive(Clone, Copy, Debug)]
    enum Last {
        Nothing,
        /// It says it as it is.
        Same,
        /// It says that there is nothing left.
        Empty,
        SameAndEmpty,
    }

    fn end_writing(last: Last, all: &str, field: &Entity<TextField>, cx: &mut VisualTestContext) {
        field.update_in(cx, |field, window, cx| {
            if let Last::Same | Last::SameAndEmpty = last {
                field.replace_text_in_range(None, all, window, cx);
            }
            if let Last::Empty | Last::SameAndEmpty = last {
                field.replace_and_mark_text_in_range(None, "", None, window, cx);
                field.replace_text_in_range(None, "", window, cx);
            }
        });
    }

    /// Whether a frame asked the system to end what it was writing.
    fn is_ending(field: &Entity<TextField>, cx: &VisualTestContext) -> bool {
        field.read_with(cx, |field, _| {
            let left = field.left_behind.as_ref();
            left.is_some_and(|left| left.is_ending)
        })
    }

    #[gpui::test]
    fn moving_the_cursor_leaves_what_an_input_method_was_writing(cx: &mut TestAppContext) {
        for (moves, expected) in Moves::all() {
            for last in [Last::Same, Last::Empty, Last::SameAndEmpty] {
                let (field, mut cx, places) = writing_in_the_middle(cx);
                moves.start(places, &mut cx);
                assert_eq!(text(&field, &cx), "aかz", "{moves:?}");
                field.update_in(&mut cx, |field, window, cx| {
                    assert_eq!(field.marked_text_range(window, cx), None, "{moves:?}");
                });
                // A key already draws one.
                if !is_ending(&field, &cx) {
                    cx.run_frame();
                }
                assert!(is_ending(&field, &cx), "{moves:?}");
                end_writing(last, "か", &field, &mut cx);
                moves.finish(places, &mut cx);
                assert_eq!(text(&field, &cx), "aかz", "{moves:?}, {last:?}");
                cx.simulate_input("x");
                assert_eq!(text(&field, &cx), expected, "{moves:?}, {last:?}");
            }
        }
    }

    #[gpui::test]
    fn what_arrives_before_the_next_frame_goes_where_the_cursor_is(cx: &mut TestAppContext) {
        // A key can end what was written before the system is asked to.
        for last in [Last::Nothing, Last::Same, Last::SameAndEmpty] {
            let (field, mut cx, places) = writing_in_the_middle(cx);
            Moves::Click.start(places, &mut cx);
            end_writing(last, "か", &field, &mut cx);
            field.update_in(&mut cx, |field, window, cx| {
                field.replace_text_in_range(None, "x", window, cx);
            });
            assert_eq!(text(&field, &cx), "xaかz", "{last:?}");
        }
    }

    /// Draws one frame, and says whether the system can write in the field after it.
    fn accepts_after_a_frame(field: &Entity<TextField>, cx: &mut VisualTestContext) -> bool {
        cx.run_frame();
        field.update_in(cx, |field, window, cx| field.accepts_text_input(window, cx))
    }

    #[gpui::test]
    fn the_system_is_asked_to_end_what_it_was_writing(cx: &mut TestAppContext) {
        for (last, all, expected) in [
            (Last::Nothing, "か", "xaかz"),
            (Last::Empty, "か", "xaかz"),
            (Last::SameAndEmpty, "か", "xaかz"),
            // The person wrote more before the frame.
            (Last::Same, "かk", "kxaかz"),
            // It says the same in another way.
            (Last::Same, "蚊", "xaかz"),
        ] {
            let (field, mut cx, places) = writing_in_the_middle(cx);
            Moves::Click.start(places, &mut cx);
            field.update_in(&mut cx, |field, window, cx| {
                field.replace_and_mark_text_in_range(None, all, None, window, cx);
            });
            assert_eq!(text(&field, &cx), "aかz", "{all}");

            assert!(!accepts_after_a_frame(&field, &mut cx), "{all}");
            end_writing(last, all, &field, &mut cx);
            assert!(accepts_after_a_frame(&field, &mut cx), "{all}");
            cx.simulate_input("x");
            assert_eq!(text(&field, &cx), expected, "{all}");

            // The next time, the same text is new.
            field.update_in(&mut cx, |field, window, cx| {
                field.replace_and_mark_text_in_range(None, "か", None, window, cx);
                field.replace_text_in_range(None, "か", window, cx);
            });
            let expected = expected.replacen('x', "xか", 1);
            assert_eq!(text(&field, &cx), expected, "{all}");
        }
    }

    #[gpui::test]
    fn what_is_selected_after_leaving_an_input_method_can_be_deleted(cx: &mut TestAppContext) {
        let (field, mut cx, places) = writing_in_the_middle(cx);
        Moves::ShiftClick.start(places, &mut cx);
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(&field, &cx), "z");
    }

    #[gpui::test]
    fn deleting_while_an_input_method_writes_deletes_what_it_was_writing(cx: &mut TestAppContext) {
        for key in ["backspace", "delete"] {
            let (field, mut cx, _) = writing_in_the_middle(cx);
            cx.simulate_keystrokes(key);
            assert_eq!(text(&field, &cx), "az", "{key}");
            cx.simulate_input("x");
            assert_eq!(text(&field, &cx), "axz", "{key}");
        }
    }

    #[gpui::test]
    fn it_does_not_change_while_it_is_not_enabled(cx: &mut TestAppContext) {
        let (field, mut cx) = field(false, cx);
        cx.simulate_input("abc");
        field.update(&mut cx, |field, cx| field.set_enabled(false, cx));
        cx.run_until_parked_with_frame();
        cx.simulate_input("d");
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(&field, &cx), "abc");
    }
}
