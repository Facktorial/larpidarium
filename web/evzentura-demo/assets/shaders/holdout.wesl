// Holdout: writes depth but no colour (transparent black), so a drawn figure behind this mesh
// is covered in the drawn-figure image (crate::sprite).

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
