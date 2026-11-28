use std::sync::{Mutex, OnceLock};

use gst::glib;
use gst::prelude::*;
use gst::subclass::prelude::*;
use gstreamer as gst;

static RENDERED_SECS: Mutex<Vec<f64>> = Mutex::new(Vec::new());
static PREROLLED_SECS: Mutex<Vec<f64>> = Mutex::new(Vec::new());

pub fn install() {
    static TRACER: OnceLock<RenderTracer> = OnceLock::new();
    gst::init().expect("gst init");
    TRACER.get_or_init(glib::Object::new::<RenderTracer>);
    let registry = gst::Registry::get();
    for factory in registry.features_filtered(|feature| feature.is::<gst::ElementFactory>(), false)
    {
        let factory = factory
            .downcast::<gst::ElementFactory>()
            .expect("element factory");
        if factory.has_type(gst::ElementFactoryType::SINK | gst::ElementFactoryType::MEDIA_AUDIO) {
            factory.set_rank(gst::Rank::NONE);
        }
    }
    if let Some(sink) = gst::ElementFactory::find("fakeaudiosink") {
        sink.set_rank(gst::Rank::PRIMARY);
    }
}

pub fn clear() {
    RENDERED_SECS.lock().unwrap().clear();
    PREROLLED_SECS.lock().unwrap().clear();
}

pub fn rendered_secs() -> Vec<f64> {
    RENDERED_SECS.lock().unwrap().clone()
}

pub fn prerolled_secs() -> Vec<f64> {
    PREROLLED_SECS.lock().unwrap().clone()
}

fn record_into(times: &'static Mutex<Vec<f64>>) -> impl Fn(&[glib::Value]) -> Option<glib::Value> {
    move |values| {
        let buffer = values[1].get::<gst::Buffer>().ok()?;
        let pts = buffer.pts()?;
        times.lock().unwrap().push(pts.seconds_f64());
        None
    }
}

glib::wrapper! {
    pub struct RenderTracer(ObjectSubclass<imp::RenderTracer>)
        @extends gst::Tracer, gst::Object;
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct RenderTracer;

    #[glib::object_subclass]
    impl ObjectSubclass for RenderTracer {
        const NAME: &'static str = "SoneTestRenderTracer";
        type Type = super::RenderTracer;
        type ParentType = gst::Tracer;
    }

    impl ObjectImpl for RenderTracer {
        fn constructed(&self) {
            self.parent_constructed();
            self.register_hook(TracerHook::ElementNew);
        }
    }

    impl GstObjectImpl for RenderTracer {}

    impl TracerImpl for RenderTracer {
        fn element_new(&self, _: u64, element: &gst::Element) {
            if element
                .factory()
                .is_none_or(|f| f.name() != "fakeaudiosink")
            {
                return;
            }
            element.set_property("signal-handoffs", true);
            element.connect("handoff", false, record_into(&RENDERED_SECS));
            element.connect("preroll-handoff", false, record_into(&PREROLLED_SECS));
        }
    }
}
