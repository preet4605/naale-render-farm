//! reelcore: a CPU renderer for signed-distance worlds. Knows nothing about any film.
//! A film (or the data-driven `kit`) implements `World`; `render::frame` turns one `World` into one picture.
pub mod accel;
pub mod m;
pub mod render;
pub mod scale;
pub mod scene;
pub mod tex;
pub mod vol;
