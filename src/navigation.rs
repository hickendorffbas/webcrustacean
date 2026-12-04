use crate::debug::debug_log_info;
use crate::dom::PostData;
use crate::html_parser::{HtmlParser, ParserState};
use crate::job_scheduler::{Task, TaskPayload};
use crate::network::url::Url;
use crate::platform::Platform;
use crate::resource_loader::{CookieStore, ResourceLoader};
use crate::ui::{self, UIState};


#[derive(Clone)]
#[cfg_attr(debug_assertions, derive(Debug))]
pub struct NavigationAction {
    pub action_type: NavigationActionType,
    pub from_address_bar: bool,
    pub https_was_inserted: bool,
}
impl NavigationAction {
    pub fn new_get(url: Url) -> NavigationAction {
        return NavigationAction { action_type: NavigationActionType::Get(url), from_address_bar: false, https_was_inserted: false };
    }
    pub fn new_get_from_addressbar(url: Url, https_was_inserted: bool) -> NavigationAction {
        return NavigationAction { action_type: NavigationActionType::Get(url), from_address_bar: true, https_was_inserted };
    }
    pub fn new_post(post_data: PostData) -> NavigationAction {
        return NavigationAction { action_type: NavigationActionType::Post(post_data), from_address_bar: false, https_was_inserted: false };
    }
    pub fn new_none() -> NavigationAction {
        return NavigationAction { action_type: NavigationActionType::None, from_address_bar: false, https_was_inserted: false };
    }

    pub fn url(&self) -> Url {
        match &self.action_type {
            NavigationActionType::None => {
                //TODO: do I really need the None variant of navigation action? Can't I just return an Option<NavigationAction> where needed?
                unreachable!();
            },
            NavigationActionType::Get(url) => return url.clone(),
            NavigationActionType::Post(post_data) => return post_data.url.clone(),
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(PartialEq, Clone)]
pub enum NavigationActionType {
    None,
    Get(Url),
    Post(PostData),
}


pub struct History {
    pub list: Vec<Url>,  //TODO: this should become a list of navigation actions, I think
    pub position: usize,
    pub currently_navigating_from_history: bool,
}


pub fn start_navigate(navigation_action: &NavigationAction, platform: &Platform, ui_state: &mut UIState, cookie_store: &CookieStore,
                      resource_loader: &mut ResourceLoader, html_parser: &mut HtmlParser) {

    match &navigation_action.action_type {
        NavigationActionType::None => {
            panic!("Illegal state"); // we should not get in this method if we have nothing to navigate to...
        },
        NavigationActionType::Get(url) => {
            debug_log_info(format!("starting navigate for {}", url.to_string()));

            ui_state.addressbar.set_text(platform, url.to_string());

            if !ui_state.history.currently_navigating_from_history {
                ui::register_in_history(ui_state, &url);
            }

            let future_task = Task::new_task_not_yet_ready(TaskPayload::StartParseHtml { html: String::new(), url: url.clone() });
            html_parser.reset(url.clone());
            html_parser.state = ParserState::WaitingForContent { task_id: future_task.id };
            resource_loader.request_text_http_get_text(&url, cookie_store.get_for_domain(&url.host), future_task, Some(navigation_action.clone()));

        },
        NavigationActionType::Post(post_data) => {
            debug_log_info(format!("starting navigate with POST for {}", post_data.url.to_string()));

            ui_state.addressbar.set_text(platform, post_data.url.to_string());

            if !ui_state.history.currently_navigating_from_history {
                //TODO: we should actually record the postdata in the history. Or actually the whole page, and not request again? How do other browsers do this?
                ui::register_in_history(ui_state, &post_data.url);
            }

            let future_task = Task::new_task_not_yet_ready(TaskPayload::StartParseHtml { html: String::new(), url: post_data.url.clone() });
            html_parser.reset(post_data.url.clone());
            html_parser.state = ParserState::WaitingForContent { task_id: future_task.id };
            resource_loader.request_text_http_post_text(&post_data.url, post_data.body.clone(), cookie_store.get_for_domain(&post_data.url.host),
                                                        future_task, Some(navigation_action.clone()));
        }
    };

    ui_state.current_scroll_x = 0.0;
    ui_state.current_scroll_y = 0.0;
    ui_state.currently_loading_page = true;
    ui_state.history.currently_navigating_from_history = false;
    ui::update_history_buttons(ui_state);
}


pub fn navigation_action_from_user(url: &str) -> NavigationAction {

    //we are not parsing the url yet, since parsing it will default to the file:// protocol
    let mut has_protocol = if let Some(pos) = url.find("://") {
        let possible_protocol = &url[..pos];
        !possible_protocol.contains('/')
    } else {
        false
    };
    if !has_protocol && url.starts_with("about:") {
        has_protocol = true;
    }

    let url = if !has_protocol {
        format!("https://{}", url)
    } else {
        url.to_string()
    };

    return NavigationAction::new_get_from_addressbar(Url::from(&url), !has_protocol);
}


pub fn progress_html_parser(parser: &mut HtmlParser, resource_loader: &mut ResourceLoader, cookie_store: &CookieStore, task_store: &mut Vec<Task>) -> bool {
    let mut any_work_was_performed = false;

    while !parser.is_done() {
        let step_has_done_work = parser.step();
        if step_has_done_work {
            any_work_was_performed = true;
        }

        let state = std::mem::replace(&mut parser.state, ParserState::ContinueParsing);
        match state {
            ParserState::ContinueParsing => {},

            ParserState::WaitingToStart => {
                parser.state = state;
                return false;
            },
            ParserState::WaitingForContent { task_id } => {
                for task in task_store.iter() {
                    if task.id == task_id && task.finished {
                        parser.state = ParserState::ContinueParsing;
                        return any_work_was_performed;
                    }
                }
                parser.state = state;
                return any_work_was_performed;
            },
            ParserState::WaitingForScriptOrStyleRun { task_id } => {
                for task in task_store.iter() {
                    if task.id == task_id && task.finished {
                        parser.state = ParserState::ContinueParsing;
                        return any_work_was_performed;
                    }
                }
                parser.state = state;
                return any_work_was_performed;
            },
            ParserState::ShouldDownloadScript(url) => {
                let future_task = Task::new_task_not_yet_ready(TaskPayload::ParseJs { source_url: url.clone(), script_data: String::new() });
                parser.state = ParserState::WaitingForScriptOrStyleRun { task_id: future_task.id };
                resource_loader.request_text_http_get_text(&url, cookie_store.get_for_domain(&url.host), future_task, None);
                return any_work_was_performed;
            },
            ParserState::ShouldDownloadStylesheet(url) => {
                let future_task = Task::new_task_not_yet_ready(TaskPayload::ParseCss { css_data: String::new() });
                parser.state = ParserState::WaitingForScriptOrStyleRun { task_id: future_task.id };
                resource_loader.request_text_http_get_text(&url, cookie_store.get_for_domain(&url.host), future_task, None);
                return any_work_was_performed;
            },
            ParserState::ShouldExecuteScript { script, source_url } => {
                let task = Task::new(TaskPayload::ParseJs { source_url, script_data: script });
                let task_id = task.id;
                task_store.push(task);
                parser.state = ParserState::WaitingForScriptOrStyleRun { task_id };
                return any_work_was_performed;
            },
            ParserState::Done => {
                parser.state = state;
                return any_work_was_performed;
            },
        }
    };

    return any_work_was_performed;
}
