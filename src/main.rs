mod cmd;
mod color;
mod debug;
mod dom;
mod html_parser;
mod job_scheduler;
#[cfg(test)] mod jsonify; //TODO: would also like to use it for debug, not sure how to configure that. feature flag on the crate maybe?
mod layout;
mod navigation;
mod network;
mod platform;
mod renderer;
mod resource_loader;
mod script;
mod selection;
mod style;
mod tracking_iterator;
mod ui;
mod ui_components;

#[cfg(test)] mod reftests;

use std::{
    cell::RefCell,
    collections::HashMap,
    env,
    ops::DerefMut,
    thread,
    time::{Duration, Instant},
};

use arboard::Clipboard;
use sdl2::{
    event::Event as SdlEvent,
    keyboard::{Keycode, Mod as SdlKeyMod},
    mouse::MouseButton,
};

use crate::cmd::parse_command_line_options;
use crate::debug::debug_log_warn;
use crate::dom::Document;
use crate::html_parser::HtmlParser;
use crate::layout::{
    collect_content_nodes_in_walk_order_for_normal_flow,
    compute_layout,
    FullLayout,
    rebuild_dirty_layout_childs,
};
use crate::job_scheduler::{Task, TaskPayload};
use crate::navigation::{
    NavigationAction,
    NavigationActionType,
    progress_html_parser,
    start_navigate
};
use crate::renderer::render;
use crate::resource_loader::{CookieStore, ResourceLoader};
use crate::script::{js_interpreter, js_parser};
use crate::script::js_parser::js_lexer;
use crate::selection::{
    Selection,
    SelectionRect,
    set_selection_regions
};
use crate::style::{
    compute_styles,
    css_lexer,
    css_parser,
};
use crate::ui::{
    CONTENT_TOP_LEFT_X,
    CONTENT_TOP_LEFT_Y,
    FocusTarget,
    UIState,
};
use crate::ui_components::PageComponent;


//Config:
const TARGET_FPS: u32 = if cfg!(debug_assertions) { 20 } else { 60 };
const STARTING_SCREEN_WIDTH: f32 = 1400.0;
const STARTING_SCREEN_HEIGHT: f32 = 800.0;
const DEFAULT_LOCATION_TO_LOAD: &str = "about:home";
const SCROLL_SPEED: i32 = 50;
const NR_RESOURCE_LOADING_THREADS: usize = 4;
const USER_AGENT: &str = network::UA_WEBCRUSTACEAN_UBUNTU;
const DEFAULT_SCREENSHOT_DELAY_SECS: f32 = 2.0;
const MAX_TASK_MS_PER_FRAME: u128 = 8;


//Non-config constants:
const TARGET_MS_PER_FRAME: u128 = 1000 / TARGET_FPS as u128;


fn frame_time_check(start_instant: &Instant) {
    let millis_elapsed = start_instant.elapsed().as_millis();
    let sleep_time_millis = TARGET_MS_PER_FRAME as i64 - millis_elapsed as i64;
    if sleep_time_millis > 1 {
        //If we are more than a millisecond faster than what we need to reach the target FPS, we sleep
        thread::sleep(Duration::from_millis(sleep_time_millis as u64));
    } else {
        debug_log_warn(format!("we did not reach the target FPS, frametime: {}", millis_elapsed));
    }
}


fn handle_left_click(ui_state: &mut UIState, x: f32, y: f32, page_relative_mouse_y: f32, full_layout: &FullLayout, document: &Document) -> NavigationAction {
    let possible_url = ui::handle_possible_ui_click(ui_state, x, y);
    if possible_url.is_some() {
        return NavigationAction::new_get(possible_url.unwrap());
    }

    return full_layout.root_node.borrow().click(x, page_relative_mouse_y, document);
}


pub struct MouseState {
    x: i32,
    y: i32,
    click_start_x: i32,
    click_start_y: i32,
    left_down: bool,
}


fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let options = parse_command_line_options(&args)?;

    let screenshot_requested = options.screenshot_path.is_some();

    let sdl_context = sdl2::init()?;
    let mut platform = platform::init_platform(sdl_context, STARTING_SCREEN_WIDTH, STARTING_SCREEN_HEIGHT, screenshot_requested).unwrap();

    let mut resource_loader = ResourceLoader::new();

    let mut mouse_state = MouseState { x: 0, y: 0, click_start_x: 0, click_start_y: 0, left_down: false };
    let mut ui_state = UIState::new(STARTING_SCREEN_WIDTH, STARTING_SCREEN_HEIGHT);

    let mut cookie_store = CookieStore { cookies_by_domain: HashMap::new() };

    let starting_nav_action = navigation::navigation_action_from_user(options.url.as_deref().unwrap_or(DEFAULT_LOCATION_TO_LOAD));

    let full_layout_tree = RefCell::from(FullLayout::new_empty());
    let mut html_parser = HtmlParser::new(starting_nav_action.url());
    let mut task_store: Vec<Task> = Vec::new();

    let mut needs_redraw = true;
    let mut cursor_was_visible = false;


    start_navigate(&starting_nav_action, &platform, &mut ui_state, &cookie_store, &mut resource_loader, &mut html_parser);
    let navigation_start_instant = Instant::now();

    let mut event_pump = platform.sdl_context.event_pump()?;
    'main_loop: loop {
        let start_loop_instant = Instant::now();

        let start_tasks_processing_instant = Instant::now();

        let mut style_sheet_was_loaded = false;

        //TODO: the below code that runs the tasks probably needs to be in some other file (make task_store a module?), but belongs here controlflow wise:
        for task in task_store.iter_mut() {
            if task.ready && !task.finished { //TODO: we might want to clean up finished tasks at some point, but cannot do so directly, because things
                                              //      might trigger on the task being done (maybe the one blocking on it should clean it up?)

                match &task.payload {
                    TaskPayload::ParseJs { source_url, script_data } => {
                        let js_tokens = js_lexer::lex_js(&script_data, 1, 1);
                        let script = js_parser::parse_js(&js_tokens, source_url);

                        //TODO: for now we just execute the script, but we need to juse the correct execution context, so the right stuff is shared on the page
                        let mut interpreter = js_interpreter::JsInterpreter::new();
                        interpreter.run_script(&script);
                    },
                    TaskPayload::ParseCss { css_data } => {
                        let css_tokens = css_lexer::lex_css(&css_data, 1, 1);
                        let styles = css_parser::parse_css(&css_tokens);

                        for sheet_slot in html_parser.document.style_context.author_sheets.iter_mut() {
                            if sheet_slot.task_id == Some(task.id) {
                                sheet_slot.rules = styles;
                                style_sheet_was_loaded = true;
                                break;
                            }
                        }
                    },
                    TaskPayload::StartParseHtml { html, url } => {
                        //TODO: we probably want to get the url from some browsing context, not directly from the UI
                        html_parser.start(html.clone(), url.clone());

                    },
                    TaskPayload::SetImageOnDomNode { dom_node_id, image } => {
                        let node = html_parser.document.all_nodes.get(dom_node_id);
                        if node.is_some() { //This can happen when we load a new page while the image was still loading
                            node.unwrap().borrow_mut().set_image(image.as_ref().unwrap().clone(), task.id);
                        }
                    }
                }

                task.finished = true;
                if start_tasks_processing_instant.elapsed().as_millis() >= MAX_TASK_MS_PER_FRAME {
                    //stop processing tasks if we are over the time budget, so we keep the UI responsive.
                    break;
                }
            }
        }

        while resource_loader.handle_possible_finished_job(&platform, &mut task_store, &mut cookie_store, &mut ui_state) {}

        let was_loading_at_start_of_frame = ui_state.currently_loading_page;
        ui_state.currently_loading_page = resource_loader.any_jobs_in_progress()
                                          || !html_parser.is_done()
                                          || task_store.iter().any(|task| task.ready && !task.finished);
        if was_loading_at_start_of_frame || ui_state.currently_loading_page {
            needs_redraw = true;
        }

        let work_was_performed = progress_html_parser(&mut html_parser, &mut resource_loader, &cookie_store, &mut task_store);

        if work_was_performed || style_sheet_was_loaded {
            needs_redraw = true;
            let document = &mut html_parser.document;

            compute_styles(&document.document_node, &document.all_nodes, &document.style_context);

            document.document_node.borrow_mut().post_construct(&mut platform);
            document.update_all_dom_nodes(&mut cookie_store, &mut resource_loader);

            full_layout_tree.replace(layout::build_full_layout(&document, &platform.font_context));
            compute_layout(&full_layout_tree.borrow().root_node, CONTENT_TOP_LEFT_X, CONTENT_TOP_LEFT_Y,
                           &platform.font_context, false, true, ui_state.regions.content.width);

            html_parser.document.document_node.borrow_mut().mark_all_as_clean();
        }


        #[cfg(feature="timings")] let start_event_pump_instant = Instant::now();
        for event in event_pump.poll_iter() {
            match event {
                SdlEvent::Quit {..} | SdlEvent::KeyDown { keycode: Some(Keycode::Escape), .. } => {
                    break 'main_loop;
                },
                SdlEvent::Window { win_event, .. } => {
                    needs_redraw = true;
                    match win_event {
                        sdl2::event::WindowEvent::SizeChanged(width, height) => {
                            ui_state.update_window_dimensions(width as f32, height as f32);
                            html_parser.document.document_node.borrow_mut().mark_all_as_dirty();
                        },
                        _ => {},
                    }
                }
                SdlEvent::MouseMotion { x: mouse_x, y: mouse_y, xrel, yrel, .. } => {
                    mouse_state.x = mouse_x;
                    mouse_state.y = mouse_y;

                    if mouse_state.left_down {
                        needs_redraw = true;
                        let selection = Selection { point1_x: mouse_state.click_start_x as f32 + ui_state.current_scroll_x as f32,
                                                    point1_y: mouse_state.click_start_y as f32 + ui_state.current_scroll_y as f32,
                                                    point2_x: mouse_x as f32 + ui_state.current_scroll_x as f32,
                                                    point2_y: mouse_y as f32 + ui_state.current_scroll_y as f32
                                        };

                        match ui_state.focus_target {
                            FocusTarget::None => {},
                            FocusTarget::MainContent => {
                                let full_layout_tree = full_layout_tree.borrow();
                                set_selection_regions(&full_layout_tree, &selection);
                            },
                            FocusTarget::AddressBar => {
                                ui_state.addressbar.update_selection(&selection);
                            },
                            FocusTarget::ScrollBlockHori => {
                                ui_state.current_scroll_x = ui_state.main_scrollbar_hori.scroll(xrel as f32, ui_state.current_scroll_x);
                            },
                            FocusTarget::ScrollBlockVert => {
                                ui_state.current_scroll_y = ui_state.main_scrollbar_vert.scroll(yrel as f32, ui_state.current_scroll_y);
                            },
                            FocusTarget::Component(ref mut component) => {
                                match component.borrow_mut().deref_mut() {
                                    ui_components::PageComponent::Button(_) => {},
                                    ui_components::PageComponent::TextField(text_field) => {
                                        text_field.update_selection(&selection);
                                    },
                                }
                            }
                        }
                    }
                },
                SdlEvent::MouseButtonDown { mouse_btn: MouseButton::Left, x: mouse_x, y: mouse_y, .. } => {
                    needs_redraw = true;
                    mouse_state.x = mouse_x;
                    mouse_state.y = mouse_y;
                    mouse_state.click_start_x = mouse_x;
                    mouse_state.click_start_y = mouse_y;
                    mouse_state.left_down = true;

                    RefCell::borrow_mut(&full_layout_tree.borrow_mut().root_node).reset_selection();

                    ui::handle_possible_ui_mouse_down(&full_layout_tree.borrow().root_node, &html_parser.document, &mut platform, &mut ui_state, mouse_x as f32, mouse_y as f32);
                },
                SdlEvent::MouseButtonUp { mouse_btn: MouseButton::Left, x: mouse_x, y: mouse_y, .. } => {
                    needs_redraw = true;
                    mouse_state.x = mouse_x;
                    mouse_state.y = mouse_y;
                    mouse_state.left_down = false;

                    match ui_state.focus_target {
                        FocusTarget::ScrollBlockHori | FocusTarget::ScrollBlockVert => { ui_state.focus_target = FocusTarget::None; }
                        _ => {}
                    };

                    let abs_movement = (mouse_state.x - mouse_state.click_start_x).abs() + (mouse_state.y - mouse_state.click_start_y).abs();
                    let was_dragging = abs_movement > 4;

                    if !was_dragging {
                        let page_relative_mouse_y = mouse_y as f32 + ui_state.current_scroll_y;
                        let navigation_action = handle_left_click(&mut ui_state, mouse_x as f32, mouse_y as f32, page_relative_mouse_y, &full_layout_tree.borrow(), &html_parser.document);

                        //TODO: we should do this above in the next loop, just schedule the action for the next loop?
                        if navigation_action.action_type != NavigationActionType::None {
                            start_navigate(&navigation_action, &platform, &mut ui_state, &cookie_store, &mut resource_loader, &mut html_parser);
                        }
                    }
                },
                SdlEvent::MouseWheel { x, y, direction, .. } => {
                    needs_redraw = true;
                    match direction {
                        sdl2::mouse::MouseWheelDirection::Normal => {
                            //TODO: someday it might be nice to implement smooth scrolling (animate the movement over frames)
                            if x != 0 {
                                let new_page_scroll_x = ui_state.current_scroll_x - (x * -1 * SCROLL_SPEED) as f32;
                                ui_state.current_scroll_x = ui_state.main_scrollbar_hori.update_scroll(new_page_scroll_x);
                            }
                            if y != 0 {
                                let new_page_scroll_y = ui_state.current_scroll_y - (y * SCROLL_SPEED) as f32;
                                ui_state.current_scroll_y = ui_state.main_scrollbar_vert.update_scroll(new_page_scroll_y);
                            }
                        },
                        sdl2::mouse::MouseWheelDirection::Flipped => {},
                        sdl2::mouse::MouseWheelDirection::Unknown(_) => debug_log_warn("Unknown mousewheel direction!"),
                    }
                },
                SdlEvent::KeyDown { keycode, keymod, .. } => {
                    needs_redraw = true;
                    if keycode.is_some() {
                        let key_code = platform.convert_key_code(&keycode.unwrap());
                        ui::handle_keyboard_input(&mut platform, None, key_code, &mut ui_state);

                        if keymod.contains(SdlKeyMod::LCTRLMOD) {
                            if keycode.unwrap().name() == "C" {
                                let mut text_for_clipboard = String::new();

                                match ui_state.focus_target {
                                    FocusTarget::None => {},
                                    FocusTarget::MainContent => {
                                        full_layout_tree.borrow().root_node.borrow().get_selected_text(&mut text_for_clipboard);
                                    },
                                    FocusTarget::AddressBar => {
                                        if ui_state.addressbar.has_selection_active() {
                                            text_for_clipboard = ui_state.addressbar.get_selected_text();
                                        }
                                    },
                                    FocusTarget::ScrollBlockHori => {},
                                    FocusTarget::ScrollBlockVert => {},
                                    FocusTarget::Component(ref component) => {
                                        match *component.borrow() {
                                            PageComponent::Button(_) => {}, //There is nothing to copy from a button
                                            PageComponent::TextField(ref text_field) => {
                                                text_for_clipboard = text_field.get_selected_text();
                                            }
                                        }
                                    },
                                }

                                if !text_for_clipboard.is_empty() {
                                    let result = Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text_for_clipboard));
                                    if let Err(error) = result {
                                        debug_log_warn(format!("Could not write to clipboard: {}", error));
                                    }
                                }
                            }

                            if keycode.unwrap().name() == "V" {
                                let clipboard_text = match Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
                                    Ok(text) => Some(text),
                                    Err(arboard::Error::ContentNotAvailable) => None,
                                    Err(error) => {
                                        debug_log_warn(format!("Could not read from clipboard: {}", error));
                                        None
                                    },
                                };

                                if let Some(clipboard_text) = clipboard_text {
                                    match ui_state.focus_target {
                                        FocusTarget::AddressBar => {
                                            ui_state.addressbar.insert_text(&platform, &clipboard_text);
                                        },
                                        FocusTarget::Component(ref mut component) => {
                                            match *component.borrow_mut() {
                                                PageComponent::Button(_) => {}, //There is nothing to paste in a button
                                                PageComponent::TextField(ref mut text_field) => {
                                                    text_field.insert_text(&platform, &clipboard_text);
                                                },
                                            }
                                        }
                                        _ => {},
                                    }
                                }
                            }
                        }

                        match ui_state.focus_target {
                            FocusTarget::None => {},
                            FocusTarget::MainContent => {},
                            FocusTarget::ScrollBlockHori => {},
                            FocusTarget::ScrollBlockVert => {},
                            FocusTarget::AddressBar => {
                                //TODO: I still don't understand how this interacts with TextInput below. Why only handle enter here?
                                if keycode.unwrap().name() == "Return" {
                                    let navigation_action = navigation::navigation_action_from_user(&ui_state.addressbar.text);
                                    start_navigate(&navigation_action, &platform, &mut ui_state, &cookie_store, &mut resource_loader, &mut html_parser);
                                }
                            },

                            FocusTarget::Component(ref component) => {
                                if keycode.unwrap().name() == "Return" {
                                    let dom_node = dom::find_dom_node_for_component(&component.borrow(), &html_parser.document);
                                    let navigation_action = dom_node.borrow().submit_form(&html_parser.document);
                                    start_navigate(&navigation_action, &platform, &mut ui_state, &cookie_store, &mut resource_loader, &mut html_parser);
                                }
                            },
                        }

                    }
                },
                SdlEvent::TextInput { text, .. } => {
                    needs_redraw = true;
                    ui::handle_keyboard_input(&mut platform, Some(&text), None, &mut ui_state);
                },
                _ => {},
            }
        }
        #[cfg(feature="timings")] println!("event pump elapsed millis: {}", start_event_pump_instant.elapsed().as_millis());

        let document_has_dirty_nodes = html_parser.document.update_all_dom_nodes(&cookie_store, &mut resource_loader);

        if document_has_dirty_nodes {
            needs_redraw = true;
            rebuild_dirty_layout_childs(&full_layout_tree.borrow().root_node, &html_parser.document, &platform.font_context);

            let mut content_nodes_in_selection_order = Vec::new();
            collect_content_nodes_in_walk_order_for_normal_flow(&full_layout_tree.borrow().root_node, &mut content_nodes_in_selection_order);
            full_layout_tree.borrow_mut().content_nodes_in_selection_order = content_nodes_in_selection_order;

            compute_layout(&full_layout_tree.borrow().root_node, CONTENT_TOP_LEFT_X, CONTENT_TOP_LEFT_Y,
                           &platform.font_context, false, false, ui_state.regions.content.width);

            html_parser.document.document_node.borrow_mut().mark_all_as_clean();
        }

        ui_state.current_scroll_y = ui_state.main_scrollbar_vert.update_content_size(full_layout_tree.borrow().page_height(), ui_state.current_scroll_y);
        ui_state.current_scroll_x = ui_state.main_scrollbar_hori.update_content_size(full_layout_tree.borrow().page_width(), ui_state.current_scroll_x);

        ui::update_animation_state(&mut ui_state);
        let cursor_visible = ui_components::is_text_cursor_visible(&ui_state);
        if cursor_visible != cursor_was_visible {
            needs_redraw = true;
        }
        cursor_was_visible = cursor_visible;


        let screenshot_due = screenshot_requested && navigation_start_instant.elapsed() >= options.screenshot_delay;

        if needs_redraw || screenshot_due {
            #[cfg(feature="timings")] let start_render_instant = Instant::now();
            render(&mut platform, &full_layout_tree.borrow(), &mut ui_state);
            #[cfg(feature="timings")] println!("render elapsed millis: {}", start_render_instant.elapsed().as_millis());
        }

        if screenshot_due {
            let screenshot_path = options.screenshot_path.as_ref().unwrap();
            platform.save_screenshot(screenshot_path)?;
            println!("Screenshot saved to {}", screenshot_path);
            break 'main_loop;
        }

        if needs_redraw {
            platform.present();
            needs_redraw = false;
        }

        frame_time_check(&start_loop_instant);
    }

    Ok(())
}
