//! The Part 21 parser lives in `datum-geo-step`; this reads with the kernel's progress watch.

pub use datum_geo_step::p21::{Entity, Exchange, Param};

struct Watched(std::sync::Arc<dyn crate::watch::Watch>);

impl datum_geo_step::p21::Progress for Watched {
    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }
    fn progress(&self, stage: &'static str, done: usize, total: usize) {
        self.0.progress(stage, done, total);
    }
}

/// [`datum_geo_step::p21::parse`] under the current [`crate::watch`].
pub fn parse(text: &str) -> Result<Exchange, String> {
    let watch = crate::watch::current().map(Watched);
    datum_geo_step::p21::parse_with(text, watch.as_ref().map(|w| w as &dyn datum_geo_step::p21::Progress))
}
