use std::collections::HashMap;
use std::sync::mpsc::{
    channel,
    Receiver,
    Sender,
};
use image::RgbaImage;
use threadpool::ThreadPool;

use crate::network::url::Url;
use crate::resource_loader::{
    self,
    RequestType,
    ResourceRequestResult,
};


pub enum Job {
    HttpGetText {
        location: Url,
        cookies: HashMap<String, String>,
        result_sender: Sender<JobResult>,
    },
    HttpPostText {
        location: Url,
        body: String,
        cookies: HashMap<String, String>,
        result_sender: Sender<JobResult>,
    },
    HttpGetImage {
        location: Url,
        cookies: HashMap<String, String>,
        result_sender: Sender<JobResult>,
    }
}

pub enum JobResult {
    ResourceRequestResultString {
        value: ResourceRequestResult<String>,
    },
    ResourceRequestResultImage {
        value: ResourceRequestResult<RgbaImage>,
    },
}

pub struct JobScheduler {
    pool: ThreadPool,
}

impl JobScheduler {
    pub fn new(max_concurrent_jobs: usize) -> Self {
        return Self { pool: ThreadPool::new(max_concurrent_jobs) };
    }

    pub fn submit_http_get_text_job(&self, url: &Url, cookies: HashMap<String, String>) -> Receiver<JobResult> {
        let (tx, rx) = channel();
        let job = Job::HttpGetText { location: url.clone(), cookies: cookies, result_sender: tx };
        self.pool.execute(move || Self::run_job(job));
        return rx;
    }

    pub fn submit_http_post_text_job(&self, url: &Url, body: String, cookies: HashMap<String, String>) -> Receiver<JobResult> {
        let (tx, rx) = channel();
        let job = Job::HttpPostText { location: url.clone(), body, cookies: cookies, result_sender: tx };
        self.pool.execute(move || Self::run_job(job));
        return rx;
    }

    pub fn submit_http_get_image_job(&self, url: &Url, cookies: HashMap<String, String>) -> Receiver<JobResult> {
        let (tx, rx) = channel();
        let job = Job::HttpGetImage { location: url.clone(), cookies: cookies, result_sender: tx };
        self.pool.execute(move || Self::run_job(job));
        return rx;
    }

    fn run_job(job: Job) {
        match job {
            Job::HttpGetText { location, cookies, result_sender } => {
                let result = resource_loader::load_text(&location, RequestType::Get, None, &cookies);
                let _ = result_sender.send(JobResult::ResourceRequestResultString { value: result });
            },
            Job::HttpPostText { location, body, cookies, result_sender } => {
                let result = resource_loader::load_text(&location, RequestType::Post, Some(body), &cookies);
                let _ = result_sender.send(JobResult::ResourceRequestResultString{ value: result });
            }
            Job::HttpGetImage { location, cookies, result_sender } => {
                let result = resource_loader::load_image(&location, &cookies);
                let _ = result_sender.send(JobResult::ResourceRequestResultImage { value: result });
            }
        }
    }
}
