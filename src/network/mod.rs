use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use image::RgbaImage;
use reqwest::blocking::{
    Client,
    RequestBuilder,
    Response
};
use reqwest::header::{CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use reqwest::Error;

use crate::USER_AGENT;
use crate::network::url::Url;
use crate::resource_loader::{
    CookieEntry,
    Request,
    RequestType,
    ResourceRequestResult,
};

pub mod url;
#[cfg(test)] mod tests;


static HTTP_CLIENT: LazyLock<Client>  = LazyLock::new(|| Client::builder()
    .user_agent(USER_AGENT)
    .redirect(Policy::none())
    .timeout(None)
    .connect_timeout(std::time::Duration::from_secs(10))
    .build().unwrap());


#[allow(unused)] pub const UA_FIREFOX_UBUNTU: &str = "Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:141.0) Gecko/20100101 Firefox/141.0";
#[allow(unused)] pub const UA_FIREFOX_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:141.0) Gecko/20100101 Firefox/141.0";
#[allow(unused)] pub const UA_CHROME_UBUNTU: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/139.0.0.0 Safari/537.36";
#[allow(unused)] pub const UA_WEBCRUSTACEAN_UBUNTU: &str = concat!("WebCrustacean ", env!("CARGO_PKG_VERSION"));


pub fn http_get_text(url: &Url, cookies: &HashMap<String, String>) -> ResourceRequestResult<String>  {

    let response = http_get(url, cookies);
    if !response.is_ok() {
        return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Get };
    }
    let response = response.unwrap();
    let new_cookies = extract_new_cookies(&response);

    if let Some((status, location)) = redirect_location(&response) {
        return ResourceRequestResult::Redirect { status, location, new_cookies, domain: url.host.clone() };
    }

    let mime_type = read_mime_type(&response);

    let text_result = response.text();

    if text_result.is_ok() {
        return ResourceRequestResult::Success{ body: text_result.unwrap(), new_cookies: new_cookies , domain: url.host.clone(), mime_type };
    } else {
        //TODO: I think this should be a different kind of error, since we did find the page
        return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Get };
    }
}


pub fn http_get_image(url: &Url, cookies: &HashMap<String, String>) -> ResourceRequestResult<RgbaImage> {

    let response = http_get(url, cookies);
    if !response.is_ok() {
        return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Get };
    }
    let response = response.unwrap();
    let new_cookies = extract_new_cookies(&response);

    if let Some((status, location)) = redirect_location(&response) {
        return ResourceRequestResult::Redirect { status, location, new_cookies, domain: url.host.clone() };
    }

    let image_result = image::load_from_memory(&response.bytes().unwrap());

    if image_result.is_ok() {
        return ResourceRequestResult::Success{ body: image_result.unwrap().to_rgba8(), new_cookies: new_cookies,
                                               domain: url.host.clone(), mime_type: None };
    } else {
        //TODO: I think this should be a different kind of error, since we did find the image
        return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Get };
    }
}


pub fn http_post_for_text(url: &Url, body: String, cookies: &HashMap<String, String>) -> ResourceRequestResult<String> {

    let response = http_post(url, body, cookies);

    if !response.is_ok() {
        return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Post };
    }
    let response = response.unwrap();
    let new_cookies = extract_new_cookies(&response);

    if let Some((status, location)) = redirect_location(&response) {
        return ResourceRequestResult::Redirect { status, location, new_cookies, domain: url.host.clone() };
    }

    let mime_type = read_mime_type(&response);

    let text_result = response.text();

    if text_result.is_ok() {
        return ResourceRequestResult::Success{ body: text_result.unwrap(), new_cookies: new_cookies, domain: url.host.clone(), mime_type };
    } else {
        //TODO: I think this should be a different kind of error, since we did find the page
        return ResourceRequestResult::NotFound { url: url.clone(), method: RequestType::Post }
    }
}


fn read_mime_type(response: &Response) -> Option<String> {
    let content_type = response.headers().get(CONTENT_TYPE).and_then(|t| t.to_str().ok()).map(String::from);
    let mime_type = content_type.map(|t| t.split(';').next().unwrap().trim().to_ascii_lowercase());
    return mime_type;
}


#[cfg_attr(debug_assertions, derive(Debug))]
#[derive(PartialEq)]
pub enum RedirectError {
    NonHttpScheme,
}


pub fn next_request_after_redirect(status: u16, location_header: &String, request: &Request) -> Result<Request, RedirectError> {

    let mut new_url = Url::from_base_url(location_header, Some(&request.url));

    if new_url.fragment.is_empty() {
        new_url.fragment = request.url.fragment.clone();
    }

    if new_url.scheme != "http" && new_url.scheme != "https" {
        return Err(RedirectError::NonHttpScheme);
    }

    let switch_to_get = match (status, &request.request_type) {
        (301 | 302 | 303, RequestType::Post) => true,
        _ => false,
    };

    if switch_to_get {
        return Ok(Request::get(new_url));
    }
    return Ok(Request { url: new_url, request_type: request.request_type, body: request.body.clone() });
}


fn http_get(url: &Url, cookies: &HashMap<String, String>) -> Result<Response, Error> {
    let get_operation = add_cookies(HTTP_CLIENT.get(url.to_string_without_fragment()), cookies);
    return get_operation.send();
}


fn http_post(url: &Url, body: String, cookies: &HashMap<String, String>) -> Result<Response, Error> {
    let body_len = body.len();

    let response = add_cookies(HTTP_CLIENT.post(url.to_string_without_fragment()).body(body), cookies)
        .header("Content-Length", body_len.to_string())
        .header("Content-Type", "application/x-www-form-urlencoded")  //TODO: this is not correct for file uploads
        .send();

    return response;
}


fn add_cookies(mut builder: RequestBuilder, cookies: &HashMap<String, String>) -> RequestBuilder {
    for (key, value) in cookies {
        let mut cookie_value = key.clone();
        cookie_value.push('=');
        cookie_value.push_str(value);
        builder = builder.header("Cookie", cookie_value);
    }

    return builder;
}


fn redirect_location(response: &Response) -> Option<(u16, String)> {
    let status = response.status().as_u16();
    if !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return None;
    }

    let location = response.headers().get(LOCATION)?.to_str().ok()?;
    return Some((status, location.to_string()));
}


fn extract_new_cookies(response: &Response) -> HashMap<String, CookieEntry> {
    let mut  new_cookies = HashMap::new();

    for (header_name, header_value) in response.headers() {
        if header_name == "set-cookie" {
            let header_value = header_value.to_str().unwrap();

            let mut cookie_name = String::new();
            let mut cookie_value = String::new();
            let mut equal_seen = false;
            let mut in_flags = false;

            for char in header_value.chars() {
                if char == '=' {
                    equal_seen = true;
                } else if char == ';' {
                    in_flags = true;
                } else if !equal_seen && !in_flags {
                    cookie_name.push(char);
                } else if !in_flags {
                    cookie_value.push(char);
                }

                //TODO: parse flags here
            }

            new_cookies.insert(cookie_name, CookieEntry { value: cookie_value, expiry_time: SystemTime::now() + Duration::from_hours(24) });
        }
    }

    return new_cookies;
}

