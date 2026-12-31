use core::panic;
use std::collections::HashMap;
use std::env::home_dir;
use std::fs::{self, read_dir};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::SystemTime;

use image::{
    ImageBuffer,
    ImageReader,
    RgbaImage
};

use crate::devtools;
use crate::dom::PostData;
use crate::job_scheduler::{JobResult, JobScheduler};
use crate::navigation::{NavigationAction, NavigationActionType};
use crate::network::url::Url;
use crate::network::{
    http_get_image,
    http_get_text,
    http_post_for_text,
    next_request_after_redirect,
    RedirectError,
};
use crate::NR_RESOURCE_LOADING_THREADS;
use crate::platform::Platform;
use crate::task_store::{Task, TaskStore};
use crate::ui::{self, UIState};


#[cfg(test)] mod tests;


struct ActiveJob {
    receiver: Receiver<JobResult>,
    follow_up_tasks: Vec<Task>,
    navigation_action: Option<NavigationAction>,
    request: Request,
    redirect_count: u8,
    resource_key: Option<ResourceKey>,
}


#[derive(Clone)]
pub enum LoadedResource {
    Text { body: String, mime_type: Option<String>, url: Url },
    Image(Rc<RgbaImage>),
}


fn log_info(message: String) {
    devtools::log(devtools::DevToolLogCategory::Network, devtools::DevToolLogLevel::Info, message);
}
fn log_warning(message: String) {
    devtools::log(devtools::DevToolLogCategory::Network, devtools::DevToolLogLevel::Warning, message);
}
fn log_error(message: String) {
    devtools::log(devtools::DevToolLogCategory::Network, devtools::DevToolLogLevel::Error, message);
}


pub struct ResourceLoader {
    scheduler: JobScheduler,
    active_jobs: Vec<ActiveJob>, //TODO: should these not live on the job scheduler?
}
impl ResourceLoader {
    pub fn new() -> ResourceLoader {
        let scheduler = JobScheduler::new(NR_RESOURCE_LOADING_THREADS);
        return ResourceLoader { scheduler, active_jobs: Vec::new() }
    }

    pub fn request_text_http_get_text(&mut self, url: &Url, cookies: HashMap<String, String>, tasks: Vec<Task>, from_navigation_action: Option<NavigationAction>) {
        self.submit(Request::get(url.clone()), false, cookies, tasks, from_navigation_action, 0);
    }

    pub fn request_text_http_post_text(&mut self, url: &Url, body: String, cookies: HashMap<String, String>,
                                       tasks: Vec<Task>, from_navigation_action: Option<NavigationAction>) {
        self.submit(Request::post(url.clone(), body), false, cookies, tasks, from_navigation_action, 0);
    }

    pub fn request_text_http_get_image(&mut self, url: &Url, cookies: HashMap<String, String>, tasks: Vec<Task>) {
        self.submit(Request::get(url.clone()), true, cookies, tasks, None, 0);
    }

    fn submit(&mut self, request: Request, is_image: bool, cookies: HashMap<String, String>, follow_up_tasks: Vec<Task>,
              navigation_action: Option<NavigationAction>, redirect_count: u8) {

        let resource_key = request.shared_resource_key(is_image, &navigation_action);

        if resource_key.is_some() {
            if let Some(job) = self.active_jobs.iter_mut().find(|job| job.resource_key == resource_key) {
                log_info(format!("joined running request for {}", request.url.to_string()));
                job.follow_up_tasks.extend(follow_up_tasks);
                return;
            }
        }

        let receiver = match (is_image, &request.request_type) {
            (true, _) => self.scheduler.submit_http_get_image_job(&request.url, cookies),
            (false, RequestType::Get) => self.scheduler.submit_http_get_text_job(&request.url, cookies),
            (false, RequestType::Post) => self.scheduler.submit_http_post_text_job(&request.url, request.body.clone().unwrap_or_default(), cookies),
        };

        self.active_jobs.push(ActiveJob { receiver, follow_up_tasks, navigation_action, request, redirect_count, resource_key });
    }

    pub fn any_jobs_in_progress(&self) -> bool {
        return self.active_jobs.len() > 0;
    }

    pub fn handle_possible_finished_job(&mut self, platform: &Platform, task_store: &mut TaskStore, cookie_store: &mut CookieStore,
                                        ui_state: &mut UIState) -> bool {
        //This method handles max 1 finished job, and returns whether one was handled

        let mut finshed_job_result = None;
        let finished_job_position = self.active_jobs.iter_mut().position(|job| {
            match job.receiver.try_recv() {
                Ok(data) => {
                    finshed_job_result = Some(data);
                    true
                },
                Err(TryRecvError::Empty) => false,
                _ => {
                   todo!(); //TODO: probably always an error?
                }
            }
        });

        if finished_job_position.is_none() {
            return false;
        }

        let active_job = self.active_jobs.remove(finished_job_position.unwrap());

        match finshed_job_result.unwrap() {
            JobResult::ResourceRequestResultString { value } => {
                match value {
                    ResourceRequestResult::Success { body, new_cookies, domain, mime_type } => {
                        cookie_store.store_for_domain(&domain, new_cookies);
                        task_store.make_follow_up_tasks_ready(active_job.follow_up_tasks, LoadedResource::Text { body, mime_type, url: active_job.request.url });
                    },
                    ResourceRequestResult::NotFound { url, method } => {

                        if let Some(navigation_action) = &active_job.navigation_action {
                            if navigation_action.from_address_bar && navigation_action.https_was_inserted {

                                let mut url = match active_job.navigation_action.unwrap().action_type {
                                   NavigationActionType::Get(url) => { url.clone() },
                                   _ => panic!("Invalid state"),
                                };

                                url.scheme = String::from("http");
                                ui_state.addressbar.set_text(platform, url.to_string());
                                ui::replace_current_history_entry(ui_state, &url);

                                let cookies = cookie_store.get_for_domain(&url.host);
                                let new_action = NavigationAction::new_get(url.clone());
                                self.request_text_http_get_text(&url, cookies, active_job.follow_up_tasks, Some(new_action));
                                return true;
                            }
                        }

                        finish_text_job_as_not_found(active_job.follow_up_tasks, active_job.navigation_action, &url, &method, task_store);
                    },
                    ResourceRequestResult::Redirect { status, location, new_cookies, domain } => {
                        cookie_store.store_for_domain(&domain, new_cookies);

                        if active_job.redirect_count >= 20 {
                            log_error(format!("too many redirects for {}", active_job.request.url.to_string()));
                            finish_text_job_as_not_found(active_job.follow_up_tasks, active_job.navigation_action, &active_job.request.url,
                                                         &active_job.request.request_type, task_store);
                            return true;
                        }

                        match next_request_after_redirect(status, &location, &active_job.request) {
                            Ok(request) => {
                                log_info(format!("redirect {} {} -> {}", status, active_job.request.url.to_string(), request.url.to_string()));

                                let mut navigation_action = active_job.navigation_action;
                                if let Some(navigation_action) = &mut navigation_action {
                                    navigation_action.https_was_inserted = false;
                                    navigation_action.action_type = match request.request_type {
                                        RequestType::Get => NavigationActionType::Get(request.url.clone()),
                                        RequestType::Post => NavigationActionType::Post(PostData { url: request.url.clone(),
                                                                                                   body: request.body.clone().unwrap_or_default() }),
                                    };

                                    ui_state.addressbar.set_text(platform, request.url.to_string());
                                    ui::replace_current_history_entry(ui_state, &request.url);
                                }

                                let cookies = cookie_store.get_for_domain(&request.url.host);
                                self.submit(request, false, cookies, active_job.follow_up_tasks, navigation_action, active_job.redirect_count + 1);
                            },
                            Err(RedirectError::NonHttpScheme) => {
                                log_warning(format!("redirect to non-http location {} from {}", location, active_job.request.url.to_string()));
                                finish_text_job_as_not_found(active_job.follow_up_tasks, active_job.navigation_action, &active_job.request.url,
                                                             &active_job.request.request_type, task_store);
                            },
                        }
                    },
                }
            },
            JobResult::ResourceRequestResultImage { value } => {
                let image_result = match value {
                    ResourceRequestResult::Success { body, new_cookies, domain, mime_type: _ } => {
                        cookie_store.store_for_domain(&domain, new_cookies);
                        body
                    },
                    ResourceRequestResult::NotFound { method, url } => {
                        let method_name = match method {
                            RequestType::Get => "GET",
                            RequestType::Post => "POST",
                        };
                        log_error(format!("could not load {} {}", method_name, url.to_string()));
                        fallback_image()
                    },
                    ResourceRequestResult::Redirect { status, location, new_cookies, domain } => {
                        cookie_store.store_for_domain(&domain, new_cookies);

                        if active_job.redirect_count >= 20 {
                            log_error(format!("too many redirects for {}", active_job.request.url.to_string()));
                            fallback_image()
                        } else {
                            match next_request_after_redirect(status, &location, &active_job.request) {
                                Ok(request) => {
                                    log_info(format!("redirect {} {} -> {}", status, active_job.request.url.to_string(), request.url.to_string()));
                                    let cookies = cookie_store.get_for_domain(&request.url.host);
                                    self.submit(request, true, cookies, active_job.follow_up_tasks, None, active_job.redirect_count + 1);
                                    return true;
                                },
                                Err(RedirectError::NonHttpScheme) => {
                                    log_warning(format!("redirect to non-http location {} from {}", location, active_job.request.url.to_string()));
                                    fallback_image()
                                },
                            }
                        }
                    },
                };

                task_store.make_follow_up_tasks_ready(active_job.follow_up_tasks, LoadedResource::Image(Rc::from(image_result)));
            },
        }

        return true;
    }
}


fn finish_text_job_as_not_found(follow_up_tasks: Vec<Task>, navigation_action: Option<NavigationAction>, url: &Url, method: &RequestType, task_store: &mut TaskStore) {
    let body = if let Some(navigation_action) = navigation_action {
        build_not_found_page(&navigation_action.url())
    } else {
        let method_name = match method {
            RequestType::Get => "GET",
            RequestType::Post => "POST",
        };
        log_error(format!("could not load {} {}", method_name, url.to_string()));
        String::new()
    };

    //The html parser might be waiting on this task (for scripts), so we finish it with empty content to let parsing continue
    //TODO: eventually we should probably send some information back about the failure
    task_store.make_follow_up_tasks_ready(follow_up_tasks, LoadedResource::Text { body, mime_type: None, url: url.clone() });
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(PartialEq, Clone, Copy)]
pub enum RequestType {
    Get,
    Post,
}


#[derive(PartialEq)]
pub struct ResourceKey {
    url: String,
    is_image: bool,
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct Request {
    pub url: Url,
    pub request_type: RequestType,
    pub body: Option<String>,
}
impl Request {
    pub fn get(url: Url) -> Request {
        return Request { url, request_type: RequestType::Get, body: None };
    }

    pub fn post(url: Url, body: String) -> Request {
        return Request { url, request_type: RequestType::Post, body: Some(body) };
    }

    pub fn shared_resource_key(&self, is_image: bool, navigation_action: &Option<NavigationAction>) -> Option<ResourceKey> {
        match self.request_type {
            RequestType::Get => {
                if navigation_action.is_some() {
                    None
                } else {
                    Some(ResourceKey { url: self.url.to_string_without_fragment(), is_image })
                }
            },
            RequestType::Post => None,
        }
    }
}


#[cfg_attr(debug_assertions, derive(Debug))]
pub enum ResourceRequestResult<T> {
    NotFound {
        url: Url,
        method: RequestType,
    },
    Success {
        body: T,
        new_cookies: HashMap<String, CookieEntry>,
        domain: String, //TODO: should this be domain or host?
        mime_type: Option<String>,
    },
    Redirect {
        status: u16,
        location: String,
        new_cookies: HashMap<String, CookieEntry>,
        domain: String, //TODO: should this be domain or host?
    }
}


pub struct CookieStore {
    pub cookies_by_domain: HashMap<String, CookieStoreForDomain>,
}
impl CookieStore {
    pub fn get_for_domain(&self, domain: &String) -> HashMap<String, String> {
        let mut cookies = HashMap::new();
        let domain_entries = self.cookies_by_domain.get(domain);
        if domain_entries.is_some() {
            for (key, value) in domain_entries.unwrap() {
                cookies.insert(key.clone(), value.value.clone());
            }
        }
        return cookies;
    }

    pub fn store_for_domain(&mut self, domain: &String, new_cookies: HashMap<String, CookieEntry>) {
        let mut domain_entries = self.cookies_by_domain.get_mut(domain);
        if domain_entries.is_none() {
            self.cookies_by_domain.insert(domain.clone(), HashMap::new());
            domain_entries = self.cookies_by_domain.get_mut(domain);
        }

        for entry in new_cookies {
            domain_entries.as_mut().unwrap().insert(entry.0, entry.1);
        }
    }
}

type CookieStoreForDomain = HashMap<String, CookieEntry>;


#[cfg_attr(debug_assertions, derive(Debug))]
pub struct CookieEntry {
    pub value: String,
    #[allow(dead_code)] pub expiry_time: SystemTime,  //TODO: use this
}


pub fn load_text(url: &Url, request_type: RequestType, body: Option<String>, cookies: &HashMap<String, String>) -> ResourceRequestResult<String> {
    //TODO: this should not be text specific, we need to refactor this a bit

    if url.scheme == "about" {
        if request_type == RequestType::Get {
            return ResourceRequestResult::Success { body: build_about_page(&url), new_cookies: HashMap::new(),
                                                    domain: url.host.clone(), mime_type: Some("text/html".to_string()) };
        } else {
            todo!(); //TODO: report some kind of non-crashing error
        }
    }

    if url.scheme == "file" {
        if request_type == RequestType::Get {
            let mut path = String::from("/");
            path.push_str(&url.path.join("/"));

            if Path::new(&path).is_dir() {
                return match build_folder_listing_page(&path) {
                    Some(listing_page) => ResourceRequestResult::Success { body: listing_page, new_cookies: HashMap::new(),
                                                                           domain: url.host.clone(), mime_type: Some("text/html".to_string()) },
                    None => ResourceRequestResult::NotFound { url: url.clone(), method: request_type },
                };
            }

            let read_result = fs::read_to_string(path);
            if read_result.is_err() {
                return ResourceRequestResult::NotFound { url: url.clone(), method: request_type };
            }

            return ResourceRequestResult::Success { body: read_result.unwrap(), new_cookies: HashMap::new(),
                                                    domain: url.host.clone(), mime_type: mime_type_from_file_extension(url) };
        } else {
            todo!(); //TODO: report some kind of non-crashing error
        }
    }

    let file_content_result = match request_type {
        RequestType::Get => http_get_text(url, cookies),
        RequestType::Post => http_post_for_text(url, body.unwrap_or(String::new()), cookies),
    };

    return file_content_result;
}


fn mime_type_from_file_extension(url: &Url) -> Option<String> {
    let mime_type = match url.file_extension()?.as_str() {
        "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "txt" => "text/plain",
        _ => return None,
    };
    return Some(mime_type.to_owned());
}


fn build_folder_listing_page(folder_path: &str) -> Option<String> {
    let mut entries: Vec<(String, bool)> = read_dir(folder_path).ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path().is_dir()))
        .collect();
    entries.sort_by_cached_key(|(name, is_dir)| (!*is_dir, name.to_lowercase(), name.clone()));

    let folder = folder_path.trim_end_matches('/');

    let mut html = format!("<html><h1>Listing {}/</h1>", escape_html(folder));

    if let Some(last_slash) = folder.rfind('/') {
        html += format!("<a href=\"file://{}/\">..</a><br />", escape_html(&folder[..last_slash])).as_str();
    }

    for (name, is_dir) in entries {
        let trailing_slash = if is_dir { "/" } else { "" };
        html += format!("<a href=\"file://{}/{}{}\">{}{}</a><br />",
                        escape_html(folder), escape_html(&name), trailing_slash, escape_html(&name), trailing_slash).as_str();
    }

    html += "</html>";
    return Some(html);
}


fn escape_html(text: &str) -> String {
    return text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
}


fn build_about_page(url: &Url) -> String {

    if url.path.len() == 1 && url.path.iter().next().unwrap().as_str() == "home" {
        let mut html = String::from("<html><h1>Welcome to Webcrustacean</h1>");
        html.push_str("<br><a href=\"https://en.wikipedia.org/wiki/Main_Page\">Wikipedia</a><br>");
        html.push_str("<br><a href=\"https://html.duckduckgo.com/html/\">Duck duck go</a><br>");
        let home_dir = home_dir();
        match home_dir {
            Some(home) => {
                html.push_str(&format!("<br><a href=\"file://{}/\">Your home directory</a><br>", home.display()).to_string());
            },
            None => {},
        }

        html.push_str("</html>");
        return html;
    }

    return build_not_found_page(url);
}


fn build_not_found_page(url: &Url) -> String {
    let mut html = String::from("<html><h1>Page not found</h1><br />");
    html += format!("<b>Location:</b> {}<br />", url.to_string()).as_str();
    html += "</html>";
    return html;
}


pub fn load_image(url: &Url, cookies: &HashMap<String, String>) -> ResourceRequestResult<RgbaImage> {
    if url.scheme == "file" {
        let mut local_path = String::from("//");
        local_path.push_str(&url.path.join("/"));
        let read_result = ImageReader::open(local_path);
        if read_result.is_err() {
            return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Get };
        }

        let file_data = read_result.unwrap();
        let format_guess_result = file_data.with_guessed_format();

        let dyn_image = if format_guess_result.is_ok() {
            format_guess_result.ok().unwrap().decode().expect("decoding the image failed") //TODO: we need to handle this in a better way
        } else {
            panic!("decoding the image failed"); //TODO: we need to handle this in a better way
        };

        return ResourceRequestResult::Success { body: dyn_image.to_rgba8(), new_cookies: HashMap::new(), domain: url.host.clone(), mime_type: None };
    }

    let extension = url.file_extension();
    if extension.is_some() && extension.unwrap() == "svg".to_owned() {
        //svg is currently not implemented
        log_warning(format!("Svg's are not supported currently: {}", url.to_string()));
        return ResourceRequestResult::Success {  body: fallback_image(), new_cookies: HashMap::new(), domain: url.host.clone(), mime_type: None };
    }
    if url.scheme == "data".to_owned() {
        //data scheme is currently not implemented
        log_warning(format!("the data: scheme is not supported currently: {}", url.to_string()));
        return ResourceRequestResult::Success {  body: fallback_image(), new_cookies: HashMap::new(), domain: url.host.clone(), mime_type: None };
    }

    return http_get_image(url, cookies);
}


pub fn fallback_image() -> RgbaImage {
    //TODO: this should become one of those "broken image"-images
    return ImageBuffer::new(1, 1);
}
