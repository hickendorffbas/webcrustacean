use std::collections::HashMap;

use crate::network::url::Url;
use crate::resource_loader::ResourceLoader;
use crate::task_store::{Task, TaskPayload};


#[test]
fn test_same_image_requested_twice_shares_one_job() {
    let mut resource_loader = ResourceLoader::new();

    for url in ["file:///does/not/exist.png", "file:///does/not/exist.png#fragment"] {
        let task = Task::new_task_not_yet_ready(TaskPayload::SetImageOnDomNode { dom_node_id: 1, image: None });
        resource_loader.request_text_http_get_image(&Url::from(&String::from(url)), HashMap::new(), vec![task]);
    }

    assert_eq!(resource_loader.active_jobs.len(), 1);
    assert_eq!(resource_loader.active_jobs[0].follow_up_tasks.len(), 2);
}
