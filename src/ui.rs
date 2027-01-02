use std::cell::RefCell;
use std::ops::DerefMut;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::color::Color;
use crate::devtools;
use crate::dom::Document;
use crate::layout::{FullLayout, LayoutNode};
use crate::navigation::{History, NavigationAction};
use crate::network::url::Url;
use crate::platform::fonts::Font;
use crate::platform::{
    KeyCode,
    Platform,
    Position
};
use crate::ui_components::{
    NavigationButton,
    PageComponent,
    Scrollbar,
    TextField
};

pub const HEADER_HEIGHT: f32 = 50.0;
pub const MIN_CONTENT_HEIGHT: f32 = 100.0;

pub const UI_BASIC_COLOR: Color = Color::new(212, 208, 200);
pub const UI_BASIC_DARKER_COLOR: Color = Color::new(116, 107, 90);

pub const SCROLLBARS_WIDTH: f32 = 20.0;
pub const DEV_TOOL_ROW_HEIGHT: f32 = 18.0;
pub const DEV_TOOL_TITLE_ROW_HEIGHT: f32 = 24.0;


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        return self.x <= x && self.x + self.width > x && self.y <= y && self.y + self.height > y;
    }
}


pub struct DevToolsPanel {
    open: bool,
    height: f32
}


pub enum UiRegionType {
    Header,
    Content,
    ScrollbarVert,
    ScrollbarHori,
    ScrollbarCorner,
    Devtools,
}


pub struct UiRegions {
    pub header: Rect,
    pub content: Rect,
    pub scrollbar_vert: Rect,
    pub scrollbar_hori: Rect,
    pub scrollbar_corner: Rect,
    pub devtools: Rect,
}
impl UiRegions {
    fn new(screen_width: f32, screen_height: f32, devtools_height: f32) -> UiRegions {
        let header = Rect { x: 0.0, y: 0.0, width: screen_width, height: HEADER_HEIGHT };
        let devtools = Rect { x: 0.0, y: screen_height - devtools_height, width: screen_width, height: devtools_height };
        let scrollbar_hori = Rect { x: 0.0, y: devtools.y - SCROLLBARS_WIDTH, width: screen_width - SCROLLBARS_WIDTH, height: SCROLLBARS_WIDTH };
        let scrollbar_vert = Rect { x: screen_width - SCROLLBARS_WIDTH, y: HEADER_HEIGHT, width: SCROLLBARS_WIDTH, height: scrollbar_hori.y - HEADER_HEIGHT };
        let scrollbar_corner = Rect { x: scrollbar_vert.x, y: scrollbar_hori.y, width: SCROLLBARS_WIDTH, height: SCROLLBARS_WIDTH };
        let content = Rect { x: 0.0, y: HEADER_HEIGHT, width: scrollbar_vert.x, height: scrollbar_hori.y - HEADER_HEIGHT };

        return UiRegions { header, content, scrollbar_vert, scrollbar_hori, scrollbar_corner, devtools }
    }

    pub fn region_at(&self, x: f32, y: f32) -> Option<UiRegionType> {
        if self.header.contains(x, y)           { return Some(UiRegionType::Header); }
        if self.content.contains(x, y)          { return Some(UiRegionType::Content); }
        if self.scrollbar_vert.contains(x, y)   { return Some(UiRegionType::ScrollbarVert); }
        if self.scrollbar_hori.contains(x, y)   { return Some(UiRegionType::ScrollbarHori); }
        if self.scrollbar_corner.contains(x, y) { return Some(UiRegionType::ScrollbarCorner); }
        if self.devtools.contains(x, y)         { return Some(UiRegionType::Devtools); }
        return None;
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum FocusTarget {
    None,
    MainContent,
    AddressBar,
    ScrollBlockVert, //TODO: eventually we could have more scrollbars, so maybe make scrollbars page components
    ScrollBlockHori,
    Component(Rc<RefCell<PageComponent>>),
}

pub struct WindowDimensions {
    pub screen_width: f32,
    pub screen_height: f32,
}

pub struct UIState {
    pub addressbar: TextField,
    pub current_scroll_x: f32,
    pub current_scroll_y: f32,
    pub back_button: NavigationButton,
    pub forward_button: NavigationButton,
    pub history: History,
    pub currently_loading_page: bool,
    pub animation_tick: u32,
    pub focus_target: FocusTarget,
    pub main_scrollbar_vert: Scrollbar, //TODO: eventually this should become a dynamic page component in the list, because there might be more than 1 scrollbar
    pub main_scrollbar_hori: Scrollbar,
    pub window_dimensions: WindowDimensions,
    pub regions: UiRegions,
    pub devtools_panel: DevToolsPanel,
}
impl UIState {
    pub fn new(screen_width: f32, screen_height: f32) -> UIState {

        let devtools_panel = DevToolsPanel { open: false, height: 250.0 };
        let regions = UiRegions::new(screen_width, screen_height, 0.0);

        let main_vertical_scrollbar = Scrollbar {
            vertical: true,
            x: regions.scrollbar_vert.x,
            y: regions.scrollbar_vert.y,
            width: regions.scrollbar_vert.width,
            height: regions.scrollbar_vert.height,
            content_size: 0.0,
            content_viewport_size: 0.0,
            block_size: regions.scrollbar_vert.height,
            block_position: HEADER_HEIGHT,
            enabled: false,
        };

        //TODO: go via a constructor (or 2, one horizontal, one vertical, for easier understanding of values)
        let main_horizontal_scrollbar = Scrollbar {
            vertical: false,
            x: regions.scrollbar_hori.x,
            y: regions.scrollbar_hori.y,
            width: regions.scrollbar_hori.width,
            height: regions.scrollbar_hori.height,
            content_size: 0.0,
            content_viewport_size: 0.0,
            block_size: screen_width - SCROLLBARS_WIDTH,
            block_position: 0.0,
            enabled: false,
        };

        let mut ui_state = UIState {
            addressbar: TextField::new(100.0, 10.0, screen_width - 200.0, 35.0, true, true),
            current_scroll_x: 0.0,
            current_scroll_y: 0.0,
            back_button: NavigationButton { x: 15.0, y: 15.0, forward: false, enabled: false },
            forward_button: NavigationButton { x: 55.0, y: 15.0, forward: true, enabled: false },
            history: History { list: Vec::new(), position: 0, currently_navigating_from_history: false },
            currently_loading_page: false,
            animation_tick: 0,
            focus_target: FocusTarget::None,
            main_scrollbar_vert: main_vertical_scrollbar,
            main_scrollbar_hori: main_horizontal_scrollbar,
            window_dimensions: WindowDimensions { screen_height, screen_width },
            regions,
            devtools_panel,
        };

        ui_state.update_window_dimensions(screen_width, screen_height);

        return ui_state;
    }

    pub fn update_window_dimensions(&mut self, screen_width: f32, screen_height: f32) {
        self.window_dimensions.screen_width = screen_width;
        self.window_dimensions.screen_height = screen_height;

        let max_devtools_height = f32::max(0.0, screen_height - HEADER_HEIGHT - SCROLLBARS_WIDTH - MIN_CONTENT_HEIGHT);
        let devtools_height = if self.devtools_panel.open { f32::min(self.devtools_panel.height, max_devtools_height) } else { 0.0 };
        self.regions = UiRegions::new(screen_width, screen_height, devtools_height);

        self.main_scrollbar_vert.set_bounds(&self.regions.scrollbar_vert, self.current_scroll_y);
        self.main_scrollbar_hori.set_bounds(&self.regions.scrollbar_hori, self.current_scroll_x);

        self.addressbar.width = screen_width - 200.0;
    }

    pub fn toggle_devtools(&mut self) {
        self.devtools_panel.open = !self.devtools_panel.open;
        self.update_window_dimensions(self.window_dimensions.screen_width, self.window_dimensions.screen_height);
    }

    pub fn update_animation_state(&mut self) {
        let current_millis = SystemTime::now().duration_since(UNIX_EPOCH)
                                    .expect("Time went backwards, please check if you entered a wormhole").as_millis();
        self.animation_tick = (current_millis % 10_000) as u32;
    }

    pub fn update_history_buttons(&mut self) {
        self.forward_button.enabled = self.history.list.len() > self.history.position + 1;
        self.back_button.enabled = self.history.position > 0;
    }

    pub fn register_in_history(&mut self, url: &Url) {
        if self.history.list.len() > (self.history.position + 1) {
            let last_idx_to_keep = self.history.position;
            for idx in ((last_idx_to_keep + 1)..self.history.list.len()).rev() {
                self.history.list.remove(idx);
            }
        }
        self.history.list.push(url.clone());
        self.history.position = self.history.list.len() - 1;
        if self.history.position > 0 {
            self.back_button.enabled = true;
        }
    }

    pub fn replace_current_history_entry(&mut self, url: &Url) {
        if let Some(entry) = self.history.list.get_mut(self.history.position) {
            *entry = url.clone();
        }
    }

    pub fn page_to_window_coordinates(&self, x: f32, y: f32) -> (f32, f32) {
        return (x - self.current_scroll_x + self.regions.content.x,
                y - self.current_scroll_y + self.regions.content.y)
    }

    pub fn window_to_page_coordinates(&self, x: f32, y: f32) -> (f32, f32) {
        return (x + self.current_scroll_x - self.regions.content.x,
                y + self.current_scroll_y - self.regions.content.y)
    }
}

pub fn render_ui(platform: &mut Platform, ui_state: &mut UIState) {
    render_header(platform, ui_state);

    ui_state.main_scrollbar_vert.render(platform);
    ui_state.main_scrollbar_hori.render(platform);

    //render the box on the right bottom that is between the 2 scrollbars
    platform.fill_rect(ui_state.regions.scrollbar_corner.x, ui_state.regions.scrollbar_corner.y,
                       ui_state.regions.scrollbar_corner.width, ui_state.regions.scrollbar_corner.height, UI_BASIC_COLOR, 255);

    if ui_state.devtools_panel.open {
        render_devtools(platform, ui_state);
    }
}


pub fn handle_keyboard_input(platform: &mut Platform, input: Option<&String>, key_code: Option<KeyCode>, ui_state: &mut UIState) {

    match &ui_state.focus_target {
        FocusTarget::None => {},
        FocusTarget::MainContent => {},
        FocusTarget::AddressBar => {
            ui_state.addressbar.handle_keyboard_input(platform, input, key_code);
        },
        FocusTarget::ScrollBlockVert => {},
        FocusTarget::ScrollBlockHori => {},
        FocusTarget::Component(component) => {
            match component.borrow_mut().deref_mut() {
                PageComponent::Button(_) => {
                    todo!(); //TODO: handle enter here
                }
                PageComponent::TextField(text_field) => {
                    text_field.handle_keyboard_input(platform, input, key_code);
                },
            }
        },
    }
}


pub fn handle_left_click(ui_state: &mut UIState, x: f32, y: f32, full_layout: &FullLayout, document: &Document) -> NavigationAction {
    match ui_state.regions.region_at(x, y) {
        Some(UiRegionType::Header) => {
            let possible_url = ui_state.back_button.click(x, y, &mut ui_state.history);
            if possible_url.is_some() {
                return NavigationAction::new_get(possible_url.unwrap());
            }
            let possible_url = ui_state.forward_button.click(x, y, &mut ui_state.history);
            if possible_url.is_some() {
                return NavigationAction::new_get(possible_url.unwrap());
            }
            return NavigationAction::new_none();
        },
        Some(UiRegionType::Content) => {
            let (page_relative_mouse_x, page_relative_mouse_y) = ui_state.window_to_page_coordinates(x, y);
            return full_layout.root_node.borrow().click(page_relative_mouse_x, page_relative_mouse_y, document);
        },
        Some(UiRegionType::ScrollbarVert) | Some(UiRegionType::ScrollbarHori) | Some(UiRegionType::ScrollbarCorner) | Some(UiRegionType::Devtools) | None => {
            return NavigationAction::new_none();
        },
    }
}


pub fn handle_possible_ui_mouse_down(root_layout_node: &Rc<RefCell<LayoutNode>>, document: &Document, platform: &mut Platform, ui_state: &mut UIState, x: f32, y: f32) {
    let mut any_text_field_has_focus = false;

    match ui_state.regions.region_at(x, y) {
        Some(UiRegionType::Header) => {
            if ui_state.addressbar.is_inside(x, y) {
                let had_focus = ui_state.addressbar.has_focus(&ui_state.focus_target);
                ui_state.focus_target = FocusTarget::AddressBar;
                ui_state.addressbar.mouse_down(x, y, had_focus);
                any_text_field_has_focus = true;
            } else {
                ui_state.focus_target = FocusTarget::None;
            }
        },
        Some(UiRegionType::ScrollbarHori) | Some(UiRegionType::ScrollbarVert) => {
            if ui_state.main_scrollbar_hori.is_on_scrollblock(x, y) {
                ui_state.focus_target = FocusTarget::ScrollBlockHori;
            } else if ui_state.main_scrollbar_vert.is_on_scrollblock(x, y) {
                ui_state.focus_target = FocusTarget::ScrollBlockVert;
            } else {
                ui_state.focus_target = FocusTarget::None;
            }
        },
        Some(UiRegionType::Content) => {
            let (page_x, page_y) = ui_state.window_to_page_coordinates(x, y);

            root_layout_node.borrow_mut().reset_selection();

            let mut component_found = false;

            let possible_dom_node = root_layout_node.borrow().find_dom_node_at_position(page_x, page_y);
            if possible_dom_node.is_some() {
                let dom_node = possible_dom_node.unwrap();
                let borr_dom_node = dom_node.borrow();
                if borr_dom_node.page_component.is_some() {
                    let rc_component_clone = borr_dom_node.page_component.as_ref().unwrap().clone();

                    let had_focus = match &ui_state.focus_target {
                        FocusTarget::Component(component) => component.borrow().get_id() == rc_component_clone.borrow().get_id(),
                        _ => false,
                    };
                    ui_state.focus_target = FocusTarget::Component(rc_component_clone);
                    component_found = true;

                    match borr_dom_node.page_component.as_ref().unwrap().borrow_mut().deref_mut() {
                        PageComponent::Button(_) => { },
                        PageComponent::TextField(text_field) => {
                            any_text_field_has_focus = true;
                            text_field.mouse_down(page_x, page_y, had_focus);
                        },
                    }
                }
            }

            if !component_found {
                ui_state.focus_target = FocusTarget::MainContent;
            }

        },
        Some(UiRegionType::ScrollbarCorner) | Some(UiRegionType::Devtools) | None => {
            ui_state.focus_target = FocusTarget::None;
        },
    }

    if any_text_field_has_focus {
        platform.enable_text_input();
    } else {
        platform.disable_text_input();
    }

    clear_other_focus(ui_state, document);
}


fn clear_other_focus(ui_state: &mut UIState, document: &Document) {

    let mut component_id_with_focus = None;
    let mut addressbar_has_focus = false;

    match &ui_state.focus_target {
        FocusTarget::None => {},
        FocusTarget::MainContent => {},
        FocusTarget::ScrollBlockVert => {},
        FocusTarget::ScrollBlockHori => {},
        FocusTarget::AddressBar => { addressbar_has_focus = true; },
        FocusTarget::Component(component) => {
            component_id_with_focus = Some(component.borrow().get_id())
        }
    }

    if !addressbar_has_focus {
        ui_state.addressbar.clear_selection();
    }

    for node in document.all_nodes.values() {
        let node_borr = node.borrow();
        if node_borr.page_component.is_some() {
            if component_id_with_focus.is_none() || node_borr.page_component.as_ref().unwrap().borrow().get_id() != component_id_with_focus.unwrap() {
                match node_borr.page_component.as_ref().unwrap().borrow_mut().deref_mut() {
                    PageComponent::Button(_) => { }
                    PageComponent::TextField(text_field) => {
                        text_field.clear_selection();
                    },
                }
            }
        }
    }

}


fn render_header(platform: &mut Platform, ui_state: &UIState) {
    let header = &ui_state.regions.header;
    platform.fill_rect(header.x, header.y, header.width, header.height, Color::WHITE, 255);

    let bottom_line_y = header.y + header.height - 1.0;
    platform.draw_line(Position { x: header.x, y: bottom_line_y },
                       Position { x: header.x + header.width, y: bottom_line_y },
                       Color::BLACK);

    if ui_state.currently_loading_page {
        render_spinner(platform, ui_state);
    }

    ui_state.back_button.render(platform);
    ui_state.forward_button.render(platform);
    ui_state.addressbar.render(&ui_state, platform, 0.0, 0.0);
}


fn render_spinner(platform: &mut Platform, ui_state: &UIState) {
    let block_size = 5.0;
    let block_spacing = 15.0;
    let spinner_x_pos = ui_state.addressbar.x + ui_state.addressbar.width + 15.0;
    let spinner_y_pos = (ui_state.addressbar.y + ui_state.addressbar.height / 2.0) - (block_size / 2.0);

    let number_of_blocks = ((ui_state.animation_tick % 750) / 250) + 1; //we always want at least 1 block, to show the spinner is active

    if number_of_blocks > 0 {
        platform.fill_rect(spinner_x_pos, spinner_y_pos, block_size, block_size, Color::BLACK, 255);
    }
    if number_of_blocks > 1 {
        platform.fill_rect(spinner_x_pos + block_spacing, spinner_y_pos, block_size, block_size, Color::BLACK, 255);
    }
    if number_of_blocks > 2 {
        platform.fill_rect(spinner_x_pos + (block_spacing * 2.0), spinner_y_pos, block_size, block_size, Color::BLACK, 255);
    }
}


fn render_devtools(platform: &mut Platform, ui_state: &UIState) {
    let devtools_region = &ui_state.regions.devtools;
    platform.set_clip_rect(devtools_region.x, devtools_region.y, devtools_region.width, devtools_region.height);

    let amount_of_rows = ((devtools_region.height - DEV_TOOL_TITLE_ROW_HEIGHT) / DEV_TOOL_ROW_HEIGHT).floor() as usize;
    let (items, total_items_count) = devtools::newest_entries(amount_of_rows);

    let font = Font::default_with_formatting(false, false, 14);
    let font_bold = Font::default_with_formatting(true, false, 20);

    platform.fill_rect(devtools_region.x, devtools_region.y, devtools_region.width, 1.0, Color::BLACK, 255);
    platform.render_text(&format!("Log messages ({total_items_count})"), 50.0, devtools_region.y, &font_bold, Color::BLACK);

    let mut item_idx = 0;
    for item in items {
        let y = devtools_region.y + DEV_TOOL_TITLE_ROW_HEIGHT + (item_idx as f32 * DEV_TOOL_ROW_HEIGHT);
        platform.render_text(&item.message, 50.0, y, &font, Color::BLACK);
        item_idx += 1;
    }

    platform.clear_clip_rect();
}
