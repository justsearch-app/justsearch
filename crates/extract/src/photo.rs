//! When and near which town a photo was taken, as its camera noted.
//!
//! The camera's position itself is never kept: only the number of the
//! nearest settlement and how far it is, so that a saved index does not
//! say where someone lives.

/// Lines `taken 2023-10-14T12:33` (the camera's clock) and `near 2267057 3`
/// (GeoNames number, whole kilometres). None without either.
pub(crate) fn told(bytes: &[u8]) -> Option<String> {
    let shot = jsr_pictures::shot(bytes).ok()?;
    let mut out = String::new();
    if let Some(t) = shot.taken {
        out.push_str(&format!(
            "taken {:04}-{:02}-{:02}T{:02}:{:02}\n",
            t.year, t.month, t.day, t.hour, t.minute
        ));
    }
    if let Some((north, east)) = shot.position
        && !crate::containers::plant("photo-place-unkept")
        && let Some(near) = jsr_places::nearest(north, east)
    {
        out.push_str(&format!("near {} {}\n", near.id, near.km));
    }
    (!out.is_empty()).then_some(out)
}
