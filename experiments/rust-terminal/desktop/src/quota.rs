//! Draw quota rings directly at the two UI sizes, without parsing or scaling SVG.
use pyo3::{prelude::*, types::PyBytes};
#[path = "../../src/rings.rs"]
mod rings;
use rings::raster;
#[pyfunction]
#[pyo3(signature = (compact, color, remaining))]
pub fn quota_ring(
    py: Python<'_>,
    compact: bool,
    color: u32,
    remaining: Option<f32>,
) -> Bound<'_, PyBytes> {
    PyBytes::new(py, &raster(compact, color, remaining))
}
