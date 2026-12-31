use crate::network::url::Url;
use crate::network::{next_request_after_redirect, RedirectError};
use crate::resource_loader::{Request, RequestType};


#[test]
fn test_basic_url_parsing() {
    assert_eq!(Url::from(&String::from("http://www.google.com/page")), build_url("http", "www.google.com", &vec![String::from("page")]));
    assert_eq!(Url::from(&String::from("http://www.google.com/")), build_url("http", "www.google.com", &vec![String::new()]));
    assert_eq!(Url::from(&String::from("http://www.google.com")), build_url("http", "www.google.com", &Vec::new()));
}


#[test]
fn test_to_string_is_symmetrical() {
    let url_str = "http://www.google.com/page";
    assert_eq!(Url::from(&String::from(url_str)).to_string(), url_str);

    let url_str = "file:///some/path/to/file.txt";
    assert_eq!(Url::from(&String::from(url_str)).to_string(), url_str);

    let url_str = "http://localhost:8000/page.html";
    assert_eq!(Url::from(&String::from(url_str)).to_string(), url_str);

    let url_str = "http://www.google.com/page?a=1#section";
    assert_eq!(Url::from(&String::from(url_str)).to_string(), url_str);
}


#[test]
fn test_from_possible_relative_url() {
    let current_url = Url::from(&String::from("http://www.google.com/page1"));

    assert_eq!(Url::from_base_url(&String::from("/other_page"), Some(&current_url)), build_url("http", "www.google.com", &vec![String::from("other_page")]));
    assert_eq!(Url::from_base_url(&String::from("/other_folder/page"), Some(&current_url)),
               build_url("http", "www.google.com", &vec![String::from("other_folder"), String::from("page")]));
    assert_eq!(Url::from_base_url(&String::from("//www.google.com/other_folder/page"), Some(&current_url)),
               build_url("http", "www.google.com", &vec![String::from("other_folder"), String::from("page")]));

    let current_url = Url::from(&String::from("https://www.google.com/page"));
    assert_eq!(Url::from_base_url(&String::from("//google.com/other_folder/page"), Some(&current_url)),
               build_url("https", "google.com", &vec![String::from("other_folder"), String::from("page")]));
}


#[test]
fn test_file_url_parsing() {
    assert_eq!(Url::from(&String::from("file:///some/good/file.html")),
               build_url("file", "", &vec![String::from("some"), String::from("good"), String::from("file.html")]));
}


#[test]
fn test_query_parsing() {
    assert_eq!(Url::from(&String::from("http://website.com/page/index.php?question=something&x=3")),
               build_url_with_query("http", "website.com", &vec![String::from("page"), String::from("index.php")], String::from("question=something&x=3")));
}


#[test]
fn test_data_url_parsing() {
    assert_eq!(Url::from(&String::from("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAB4A")),
               build_url("data", "", &vec!["image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAB4A".to_owned()]));
}


#[test]
fn test_simple_html_file_url() {
    assert_eq!(Url::from_base_url(&String::from("new_page.html"), Some(&Url::from(&String::from("http://www.website.com/folder/page.html")))),
               build_url("http", "www.website.com", &vec!["folder".to_owned(), "new_page.html".to_owned()]));
}


#[test]
fn test_file_url_with_slash() {
    assert_eq!(Url::from_base_url(&String::from("/doc2.html"), Some(&Url::from(&String::from("file:///doc1.html")))),
               build_url("file", "", &vec!["doc2.html".to_owned()]));
}


#[test]
fn test_url_with_port() {
    let mut expected = build_url("http", "localhost", &vec![String::from("page.html")]);
    expected.port = String::from("8000");
    assert_eq!(Url::from(&String::from("http://localhost:8000/page.html")), expected);

    let mut expected = build_url("http", "localhost", &vec![String::new()]);
    expected.port = String::from("8000");
    assert_eq!(Url::from(&String::from("http://localhost:8000")), expected);

    let mut expected = build_url_with_query("http", "localhost", &vec![String::new()], String::from("a=1"));
    expected.port = String::from("8000");
    assert_eq!(Url::from(&String::from("http://localhost:8000?a=1")), expected);
    assert_eq!(Url::from(&String::from("http://localhost:08000/?a=1")), expected);
}


#[test]
fn test_redirect_relative_location_resolves_against_request_url() {
    let url = redirect(301, "other/page.html", "https://site.com/a/b/index.html", RequestType::Get, None).unwrap().url;
    assert_eq!(url.to_string(), "https://site.com/a/b/other/page.html");
}


#[test]
fn test_redirect_absolute_location_to_other_host() {
    let url = redirect(301, "https://www.site.com/ams", "https://site.com/", RequestType::Get, None).unwrap().url;
    assert_eq!(url.to_string(), "https://www.site.com/ams");
}


#[test]
fn test_redirect_keeps_request_fragment_when_location_has_none() {
    let url = redirect(302, "/new", "https://site.com/old#section", RequestType::Get, None).unwrap().url;
    assert_eq!(url.fragment, "section");

    let url = redirect(302, "/new#other", "https://site.com/old#section", RequestType::Get, None).unwrap().url;
    assert_eq!(url.fragment, "other");
}


#[test]
fn test_fragment_only_url_keeps_rest_of_base_url() {
    let base_url = Url::from(&String::from("https://site.com:8000/page?a=1"));
    assert_eq!(Url::from_base_url(&String::from("#section"), Some(&base_url)).to_string(), "https://site.com:8000/page?a=1#section");

    let base_url = Url::from(&String::from("https://site.com/page#section"));
    assert_eq!(Url::from_base_url(&String::from("#other"), Some(&base_url)).to_string(), "https://site.com/page#other");
}


fn build_url(scheme: &str, host: &str, path: &Vec<String>) -> Url {
    return Url { scheme: scheme.to_owned(), host: host.to_owned(), path: path.clone(),
                 username: String::new(), password: String::new(), port: String::new(), query: String::new(), fragment: String::new(), blob: String::new() };
}


fn build_url_with_query(scheme: &str, host: &str, path: &Vec<String>, query: String) -> Url {
    return Url { scheme: scheme.to_owned(), host: host.to_owned(), path: path.clone(), query,
                 username: String::new(), password: String::new(), port: String::new(), fragment: String::new(), blob: String::new() };
}


fn redirect(status: u16, location: &str, request_url: &str, request_type: RequestType, body: Option<String>) -> Result<Request, RedirectError> {
    let request = Request { url: Url::from(&String::from(request_url)), request_type, body };
    return next_request_after_redirect(status, &String::from(location), &request);
}
