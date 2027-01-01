use std::sync::atomic::{AtomicUsize, Ordering};

use crate::color::Color;
use crate::debug::debug_log_warn;
use crate::navigation::History;
use crate::network::url::Url;
use crate::platform::{
    fonts::Font,
    KeyCode,
    Platform,
    Position
};
use crate::selection::Selection;
use crate::ui::{
    FocusTarget,
    Rect,
    UI_BASIC_COLOR,
    UI_BASIC_DARKER_COLOR,
    UIState,
};


const TEXT_FIELD_OFFSET_FROM_BORDER: f32 = 5.0;
const CURSOR_BLINK_SPEED_MILLIS: u32 = 500;

static NEXT_COMPONENT_ID: AtomicUsize = AtomicUsize::new(1);
pub fn get_next_component_id() -> usize { NEXT_COMPONENT_ID.fetch_add(1, Ordering::Relaxed) }


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum PageComponent {
    Button(Button),
    TextField(TextField),
}
impl PageComponent {
    pub fn get_id(&self) -> usize {
        match self {
            PageComponent::Button(button) => button.id,
            PageComponent::TextField(text_field) => text_field.id,
        }
    }
    pub fn click(&mut self) {
        match self {
            PageComponent::Button(button) => button.click(),
            PageComponent::TextField(_) => {},
        }
    }
}


pub fn is_text_cursor_visible(ui_state: &UIState) -> bool {
    match &ui_state.focus_target {
        FocusTarget::AddressBar => return ui_state.addressbar.is_cursor_visible(ui_state),
        FocusTarget::Component(component) => {
            match &*component.borrow() {
                PageComponent::TextField(text_field) => return text_field.is_cursor_visible(ui_state),
                PageComponent::Button(_) => return false,
            }
        },
        _ => return false,
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct TextField {
    pub id: usize,

    pub x: f32, //NOTE: x and y are the absolute positions in the window, not content positions in the page.
    pub y: f32, //TODO: we need to make sure x and y are updated when the page is scrolled (for <input> TextFields) and disable / hide them when outside of the window
    pub width: f32,
    pub height: f32,

    pub cursor_text_position: usize, // this position means the string index it is _before_, so starts at 0, and has length string.len()
    pub text: String,

    pub select_on_first_click: bool,
    pub is_addressbar: bool,
    pub selection_start_x: f32,
    pub selection_end_x: f32,
    pub selection_start_idx: usize,
    pub selection_end_idx: usize,

    pub font: Font,
    pub char_position_mapping: Vec<f32>,
}
impl TextField {
    pub fn new(x: f32, y: f32, width: f32, height: f32, select_on_first_click: bool, is_addressbar: bool) -> TextField {
        //we currently don't allow the text to be set in this constructor, because we then also need the platform in the constructor to compute char position mappings
        //   and that would mean that the DOM construction needs the platform (font context) too. Which is not nice.
        //TODO: it would be nicer to have the font_context (and other contexts) in some kind of global
        //      -> yes, we are going to make a lazy_static PLATFORM variable
        let font = Font::default();
        return TextField { id: get_next_component_id(), x, y, width, height, cursor_text_position: 0, text: String::new(), select_on_first_click, is_addressbar,
                           selection_start_x: 0.0, selection_end_x: 0.0, selection_start_idx: 0, selection_end_idx: 0, font, char_position_mapping: Vec::new() };
    }

    pub fn render(&self, ui_state: &UIState, platform: &mut Platform, x_offset: f32, y_offset: f32) {
        platform.draw_square(self.x - x_offset, self.y - y_offset, self.width, self.height, Color::BLACK, 255);

        if self.selection_start_x != self.selection_end_x {
            let start_x = if self.selection_start_x < self.selection_end_x { self.selection_start_x } else { self.selection_end_x };
            let end_x = if self.selection_start_x < self.selection_end_x { self.selection_end_x } else { self.selection_start_x };

            let y_start = self.y + TEXT_FIELD_OFFSET_FROM_BORDER;
            let height = self.height - (TEXT_FIELD_OFFSET_FROM_BORDER * 2.0);
            platform.fill_rect(start_x - x_offset, y_start - y_offset, end_x - start_x, height, Color::DEFAULT_SELECTION_COLOR, 255);
        }

        platform.render_text(&self.text, self.x + TEXT_FIELD_OFFSET_FROM_BORDER - x_offset, self.y + TEXT_FIELD_OFFSET_FROM_BORDER - y_offset, &self.font, Color::BLACK);

        if self.is_cursor_visible(ui_state) {
            let relative_cursor_position = if self.cursor_text_position == 0 {
                0.0
            } else {
                self.char_position_mapping[self.cursor_text_position - 1]
            };

            let cursor_position = relative_cursor_position + self.x + TEXT_FIELD_OFFSET_FROM_BORDER;
            let cursor_top_bottom_margin = 2.0;
            let cursor_bottom_pos = (self.y + self.height) - cursor_top_bottom_margin;
            platform.draw_line(Position { x: cursor_position - x_offset, y: self.y + cursor_top_bottom_margin - y_offset},
                               Position { x: cursor_position - x_offset, y: cursor_bottom_pos - y_offset },
                               Color::BLACK);
        }
    }

    pub fn is_cursor_visible(&self, ui_state: &UIState) -> bool {
        //TODO: also we need to make sure we reset the cycle whenever the cursor is moved, so it stays visible while using the arrow keys quickly
        return self.has_focus(&ui_state.focus_target) && !self.has_selection_active() &&
               ui_state.animation_tick % (CURSOR_BLINK_SPEED_MILLIS * 2) > CURSOR_BLINK_SPEED_MILLIS;
    }

    pub fn has_focus(&self, focus_target: &FocusTarget) -> bool {
        match focus_target {
            FocusTarget::AddressBar => return self.is_addressbar,
            FocusTarget::Component(component) => {
                return component.borrow().get_id() == self.id;
            },
            _ => return false,
        }
    }

    pub fn update_position(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
    }

    pub fn set_text(&mut self, platform: &Platform, text: String) { //TODO: use this everywhere...
        self.clear_selection();
        self.text = text;

        if self.cursor_text_position > self.text.len() {
            self.cursor_text_position = self.text.len();
        }

        self.char_position_mapping = platform.font_context.compute_char_position_mapping(&self.font, &self.text);
    }

    pub fn insert_text(&mut self, platform: &Platform, text: &String) {
        if self.has_selection_active() {
            self.remove_selected_text(platform);
        }
        for char in text.chars() {
            self.text.insert(self.cursor_text_position, char);
            self.cursor_text_position += 1;
        }
        self.char_position_mapping = platform.font_context.compute_char_position_mapping(&self.font, &self.text);
    }

    pub fn is_inside(&self, x: f32, y: f32) -> bool {
        return x > self.x && x < (self.x + self.width) &&
               y > self.y && y < (self.y + self.height);
    }

    pub fn mouse_down(&mut self, x: f32, _: f32, had_focus: bool) {
        if self.select_on_first_click && !had_focus {
            self.selection_start_idx = 0;
            self.selection_end_idx = self.text.len() - 1;
            self.selection_start_x = self.x + TEXT_FIELD_OFFSET_FROM_BORDER;
            self.selection_end_x = self.x + TEXT_FIELD_OFFSET_FROM_BORDER + self.char_position_mapping.iter().last().unwrap();
            return;
        }

        let mut found = false;
        for (idx, x_position) in self.char_position_mapping.iter().enumerate() {
            if x_position + self.x + TEXT_FIELD_OFFSET_FROM_BORDER > x {
                self.cursor_text_position = idx;
                found = true;
                break;
            }
        }
        if !found {
            self.cursor_text_position = self.text.len();
        }

        self.clear_selection();
    }

    pub fn update_selection(&mut self, selection: &Selection) {

        let min_x = if selection.point1_x < selection.point2_x { selection.point1_x } else { selection.point2_x };
        let max_x = if selection.point1_x < selection.point2_x { selection.point2_x } else { selection.point1_x };
        let text_start_x = self.x + TEXT_FIELD_OFFSET_FROM_BORDER;

        if (min_x > self.x && min_x < (self.x + self.width)) || (max_x > self.x && max_x < (self.x + self.width)) {

            let mut found = false;
            for (idx, x_position) in self.char_position_mapping.iter().enumerate() {
                if *x_position + text_start_x > min_x {
                    let char_offset = if idx == 0 { 0.0 } else { self.char_position_mapping[idx - 1] };
                    self.selection_start_x = text_start_x + char_offset;
                    self.selection_start_idx = idx;
                    found = true;
                    break;
                }
            }
            if !found {
                self.clear_selection();
                return;
            }

            let mut found = false;
            for (idx, x_position) in self.char_position_mapping.iter().enumerate() {
                if *x_position + text_start_x > max_x {
                    self.selection_end_x = text_start_x + *x_position;
                    self.selection_end_idx = idx;
                    found = true;
                    break;
                }
            }
            if !found {
                self.selection_end_x = text_start_x + self.char_position_mapping[self.text.len() - 1];
                self.selection_end_idx = self.text.len() - 1;
            }

        } else {
            self.clear_selection();
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection_start_x = 0.0;
        self.selection_end_x = 0.0;
        self.selection_start_idx = 0;
        self.selection_end_idx = 0;
    }

    pub fn get_selected_text(&self) -> String {
        let selection_size = self.selection_end_idx - self.selection_start_idx + 1;
        return self.text.chars().skip(self.selection_start_idx).take(selection_size).collect::<String>();
    }

    fn remove_selected_text(&mut self, platform: &Platform) {
        if self.has_selection_active() {
            for _ in self.selection_start_idx..(self.selection_end_idx+1) {
                self.text.remove(self.selection_start_idx);
            }
            self.cursor_text_position = self.selection_start_idx;
            self.char_position_mapping = platform.font_context.compute_char_position_mapping(&self.font, &self.text);
            self.clear_selection();
        }
    }

    pub fn has_selection_active(&self) -> bool {
        return self.selection_start_idx != self.selection_end_idx;
    }

    pub fn handle_keyboard_input(&mut self, platform: &Platform, input: Option<&String>, key_code: Option<KeyCode>) {
        if input.is_some() {
            self.insert_text(platform, &input.unwrap());
            return;
        }

        if key_code.is_some() {
            match key_code.unwrap() {
                KeyCode::BACKSPACE => {
                    if self.has_selection_active() {
                        self.remove_selected_text(platform);
                    } else if self.cursor_text_position > 0 {
                        self.text.remove(self.cursor_text_position - 1);  //TODO: this does not work with unicode, but we probably have many more places here that don't
                        self.cursor_text_position -= 1;
                        self.char_position_mapping = platform.font_context.compute_char_position_mapping(&self.font, &self.text);
                    }
                },
                KeyCode::LEFT => {
                    self.clear_selection();
                    if self.cursor_text_position > 0 {
                        self.cursor_text_position -= 1;
                    }
                },
                KeyCode::RETURN => {
                    //This is currently handled outside of the component (for the address bar), we need to rework this now we have more text inputs on a page possibly
                },
                KeyCode::RIGHT => {
                    self.clear_selection();
                    if self.cursor_text_position < self.text.len() {
                        self.cursor_text_position += 1;
                    }
                },
                _ => {},
            }
        }
    }
}


const BUTTON_TEXT_OFFSET_FROM_BORDER: f32 = 5.0;

#[cfg_attr(debug_assertions, derive(Debug))]
pub struct Button {
    pub id: usize,
    pub x: f32, //NOTE: x and y are the absolute positions in the window, not content positions in the page.
    pub y: f32, //TODO: we need to make sure x and y are updated when the page is scrolled (for <input> TextFields) and disable / hide them when outside of the window
    pub width: f32,
    pub height: f32,
    pub text: String,
    pub font: Font,
}
impl Button {
    pub fn new(x: f32, y: f32, width: f32, height: f32, text: String) -> Button {
        //TODO: for now the width with not neccesarily be compatible with the text, but when we have a PLATFORM global we can fix this with the width of the text
        //TODO: it would be nicer to have the font_context (and other contexts) in some kind of global
        //      -> yes, we are going to make a lazy_static PLATFORM variable
        return Button { id: get_next_component_id(), x, y, width, height, text, font: Font::default()};
    }

    pub fn render(&self, platform: &mut Platform, x_offset: f32, y_offset: f32) {
        platform.draw_square(self.x - x_offset, self.y - y_offset, self.width, self.height, Color::BLACK, 255);
        platform.render_text(&self.text, self.x + BUTTON_TEXT_OFFSET_FROM_BORDER - x_offset, self.y + BUTTON_TEXT_OFFSET_FROM_BORDER - y_offset,
                             &self.font, Color::BLACK);
    }

    pub fn click(&mut self) {
        //We don't implement any actual behavior here for now, since the actual click is handled by the dom node. Later we could add animation here to show
        //   the button actually being pressed.
    }

    pub fn update_position(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
    }
}


pub struct NavigationButton {
    pub x: f32,
    pub y: f32,
    pub forward: bool, //false means its back
    pub enabled: bool, //TODO: this one is not yet set based on the history, needs to be fixed
}
impl NavigationButton {
    pub fn render(&self, platform: &mut Platform) {

        if self.forward {
            //The forward button
            let color = if self.enabled { Color::BLACK } else { Color::GRAY };
            let center_point = Position {x: self.x + 25.0, y: self.y + 10.0 };
            platform.draw_line(Position {x: self.x + 0.0, y: self.y + 10.0 }, center_point,  color);
            platform.draw_line(center_point, Position {x: self.x + 15.0, y: self.y + 20.0 }, color);
            platform.draw_line(center_point, Position {x: self.x + 15.0, y: self.y + 0.0 },  color);
        } else {
            //The back button
            let color = if self.enabled { Color::BLACK } else { Color::GRAY };
            let center_point = Position {x: self.x + 0.0, y: self.y + 10.0 };
            platform.draw_line(center_point, Position {x: self.x + 25.0, y: self.y + 10.0 }, color);
            platform.draw_line(center_point, Position {x: self.x + 10.0, y: self.y + 20.0 }, color);
            platform.draw_line(center_point, Position {x: self.x + 10.0, y: self.y + 0.0  }, color);
        }

    }
    //TODO: handle mouseover (make some mouseover background change color or something to make clearer that its a button)

    pub fn click(&mut self, x: f32, y: f32, history: &mut History) -> Option<Url> {
        //TODO: the x and y are now starting where we draw the arrow. We should make the component bigger so it covers the whole click region
        //      but then we also need to change the co-ordinates we use to draw

        //TODO: the is_inside check should live outside this component, and the click() should only be called once inside...
        let is_inside = x > (self.x - 10.0) && x < (self.x + 30.0) &&
                        y > (self.y - 10.0) && y < (self.y + 30.0);

        if is_inside && self.enabled {
            if self.forward {
                if history.list.len() > (history.position + 1) {
                    history.currently_navigating_from_history = true;
                    history.position = history.position + 1;
                    return Some(history.list.get(history.position).unwrap().clone());
                } else {
                    debug_log_warn("history button should have been disabled")
                }

            } else {
                if history.position > 0 {
                    history.currently_navigating_from_history = true;
                    history.position = history.position - 1;
                    return Some(history.list.get(history.position).unwrap().clone());
                } else {
                    debug_log_warn("history button should have been disabled")
                }

            }
        }

        return None;
    }
}


const MINIMUM_SCOLLBLOCK_SIZE: f32 = 25.0;

pub struct Scrollbar {

    pub vertical: bool,

    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,

    pub block_size: f32,
    pub block_position: f32, //TODO: might be better in relative terms? (i.e. how many pixels the block has progressed on the bar)

    pub content_size: f32,
    pub content_viewport_size: f32,

    pub enabled: bool,
}
impl Scrollbar {
    pub fn render(&self, platform: &mut Platform) {
        platform.fill_rect(self.x, self.y, self.width, self.height, UI_BASIC_COLOR, 255);

        if self.enabled {
            if self.vertical {
                platform.fill_rect(self.x, self.block_position, self.width, self.block_size, UI_BASIC_DARKER_COLOR, 255);
            } else {
                platform.fill_rect(self.block_position, self.y, self.block_size, self.height, UI_BASIC_DARKER_COLOR, 255);
            }
        }
    }

    pub fn scroll(&mut self, moved: f32, content_scroll: f32) -> f32 {
        if !self.enabled {
            return content_scroll;
        }

        let movable_space = if self.vertical {
            self.height - self.block_size
        } else {
            self.width - self.block_size
        };

        let relatively_moved = moved / movable_space;
        let content_scroll_diff = (self.content_size - self.content_viewport_size) * relatively_moved;
        return self.update_scroll(content_scroll + content_scroll_diff);
    }

    pub fn set_bounds(&mut self, bounds: &Rect, content_scroll: f32) {
        self.x = bounds.x;
        self.y = bounds.y;
        self.width = bounds.width;
        self.height = bounds.height;
        self.content_viewport_size = if self.vertical { bounds.height } else { bounds.width };

        self.update_content_size(self.content_size, content_scroll);
    }

    pub fn update_content_size(&mut self, new_content_size: f32, old_content_scroll: f32) -> f32 {
        self.content_size = new_content_size;

        self.enabled = self.content_size > self.content_viewport_size;
        let relative_size_of_scroll_block = f32::min(self.content_viewport_size / self.content_size, 1.0);

        if self.vertical {
            self.block_size = f32::max(relative_size_of_scroll_block * self.height, MINIMUM_SCOLLBLOCK_SIZE);
        } else {
            self.block_size = f32::max(relative_size_of_scroll_block * self.width, MINIMUM_SCOLLBLOCK_SIZE);
        }

        return self.update_scroll(old_content_scroll);
    }

    pub fn update_scroll(&mut self, old_content_scroll: f32) -> f32 {
        let new_content_scroll = self.clamp_scroll_position(old_content_scroll);

        if self.vertical {
            let scrollblock_distance_per_page_y = (self.height - self.block_size) / (self.content_size - self.content_viewport_size);
            self.block_position = scrollblock_distance_per_page_y * new_content_scroll + self.y;
        } else {
            let scrollblock_distance_per_page_x = (self.width - self.block_size) / (self.content_size - self.content_viewport_size);
            self.block_position = scrollblock_distance_per_page_x * new_content_scroll + self.x;
        }

        return new_content_scroll;
    }

    pub fn is_on_scrollblock(&self, x: f32, y: f32) -> bool {
        if self.vertical {
            return self.x              <= x && (self.x + self.width)                   >= x &&
                   self.block_position <= y && (self.block_position + self.block_size) >= y;
        } else {
            return self.y              <= y && (self.y + self.height)                  >= y &&
                   self.block_position <= x && (self.block_position + self.block_size) >= x;
        }
    }

    fn clamp_scroll_position(&self, content_scroll: f32) -> f32 {
        if content_scroll < 0.0 {
            return 0.0;
        }
        let mut max_scroll = (self.content_size + 1.0) - self.content_viewport_size;
        if max_scroll < 0.0 {
            max_scroll = 0.0;
        }
        if content_scroll > max_scroll {
            return max_scroll;
        }
        return content_scroll;
    }
}
