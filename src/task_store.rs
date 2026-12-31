use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use image::RgbaImage;

use crate::{MAX_TASK_MS_PER_FRAME, devtools};
use crate::devtools::{DevToolLogCategory, DevToolLogLevel};
use crate::html_parser::HtmlParser;
use crate::network::url::Url;
use crate::resource_loader::LoadedResource;
use crate::script::{js_interpreter, js_parser};
use crate::script::js_parser::js_lexer;
use crate::style::{css_lexer, css_parser};


static NEXT_TASK_ID: AtomicUsize = AtomicUsize::new(1);
fn get_next_task_id() -> usize { NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed) }


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum TaskPayload {
    ParseJs { source_url: Url, script_data: String },
    ParseCss { css_data: String },
    StartParseHtml { html: String, url: Url },
    SetImageOnDomNode { dom_node_id: usize, image: Option<Rc<RgbaImage>>}
}

#[cfg_attr(debug_assertions, derive(Debug))]
pub struct Task {
    pub id: usize,
    payload: TaskPayload,
    ready: bool,
    finished: bool,
}
impl Task {
    pub fn new(payload: TaskPayload) -> Task {
        return Task {
            id: get_next_task_id(),
            payload,
            ready: true,
            finished: false,
        };
    }
    pub fn new_task_not_yet_ready(payload: TaskPayload) -> Task {
        return Task {
            id: get_next_task_id(),
            payload,
            ready: false,
            finished: false,
        }
    }
}


pub struct TaskStore {
    tasks: Vec<Task>,
}
impl TaskStore {
    pub fn new() -> TaskStore {
        return TaskStore { tasks: Vec::new() };
    }

    pub fn run_ready_tasks(&mut self, html_parser: &mut HtmlParser) -> bool {
        //returns whether a stylesheet was loaded

        let start_tasks_processing_instant = Instant::now();
        let mut style_sheet_was_loaded = false;

        for task in self.tasks.iter_mut() {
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

        return style_sheet_was_loaded;
    }

    pub fn make_follow_up_tasks_ready(&mut self, tasks: Vec<Task>, resource: LoadedResource) {
        for mut task in tasks {
            match (&mut task.payload, resource.clone()) {
                (TaskPayload::ParseJs { script_data, .. }, LoadedResource::Text { body, .. }) => {
                    *script_data = body;
                },
                (TaskPayload::ParseCss { css_data }, LoadedResource::Text { body, mime_type, .. }) => {
                    if mime_type.is_none() || mime_type.as_ref().unwrap() == "text/css" {
                        *css_data = body;
                    } else {
                        devtools::log(DevToolLogCategory::Css, DevToolLogLevel::Warning, format!("Unsupported mime type on css: {}", mime_type.unwrap()));
                        *css_data = String::new();
                    }
                },
                (TaskPayload::StartParseHtml { html, url: payload_url }, LoadedResource::Text { body, url, .. }) => {
                    *html = body;
                    *payload_url = url;
                },
                (TaskPayload::SetImageOnDomNode { image, .. }, LoadedResource::Image(image_result)) => {
                    *image = Some(image_result);
                },
                _ => {
                    panic!("Unsupported task payload for this resource");
                }
            }

            task.ready = true;
            self.tasks.push(task);
        }
    }

    pub fn add_script_task(&mut self, source_url: Url, script_data: String) -> usize {
        let task = Task::new(TaskPayload::ParseJs { source_url, script_data });
        let task_id = task.id;
        self.tasks.push(task);
        return task_id;
    }

    pub fn is_finished(&self, task_id: usize) -> bool {
        for task in self.tasks.iter() {
            if task.id == task_id {
                return task.finished;
            }
        }
        return false;
    }

    pub fn any_tasks_ready(&self) -> bool {
        return self.tasks.iter().any(|task| task.ready && !task.finished);
    }
}
