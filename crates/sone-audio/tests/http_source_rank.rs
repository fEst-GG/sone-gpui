/// With no proxy, the soup HTTP source must win source selection over the curl one,
/// which holds only while soup outranks curl in the registry. Asserts the relation,
/// not absolute ranks, because distributions re-rank their own plugins.
#[test]
fn the_unproxied_http_source_selection_still_prefers_soup_over_curl() {
    use gstreamer::glib::translate::IntoGlib;
    use gstreamer::prelude::PluginFeatureExtManual;

    let _ = gstreamer::init();

    let soup = gstreamer::ElementFactory::find("souphttpsrc")
        .expect("souphttpsrc is the unproxied HTTP source; without it this guard is vacuous");
    let Some(curl) = gstreamer::ElementFactory::find("curlhttpsrc") else {
        // No curl means nothing can outrank soup, and the proxied path has
        // bigger problems that `HostCaps` reports at runtime.
        return;
    };

    let (soup_rank, curl_rank) = (soup.rank().into_glib(), curl.rank().into_glib());
    assert!(
        curl_rank < soup_rank,
        "curlhttpsrc ranks {curl_rank} and souphttpsrc {soup_rank}: with the \
         proxy off curl would win source selection, which is not the path this \
         work promised to leave untouched"
    );
}
