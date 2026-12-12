//! Build a bounded triangle scene from a local model. References to external assets are
//! reported by the mesh reader and never opened on behalf of a document.
use craft_raster3d::{Material, Scene, Vertex};
use std::io::Read;
use std::path::Path;

const MAX_BYTES: usize = 48 * 1024 * 1024;
const MAX_TRIANGLES: usize = 300_000;

#[derive(Default)]
pub(super) struct Model {
    pub scene: Scene,
    pub notes: Vec<String>,
    // Subtract a common origin before the rasterizer's f32 conversion.
    origin: Option<[f64; 3]>,
}

impl Model {
    fn triangle(&mut self, points: [[f64; 3]; 3], material: u32) -> Result<(), String> {
        if self.scene.indices.len() / 3 >= MAX_TRIANGLES {
            return Err("This model exceeds the mobile triangle limit.".into());
        }
        if !points.iter().flatten().all(|v| v.is_finite()) {
            return Err("The model contains an invalid coordinate.".into());
        }
        let [a, b, c] = points;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = n[0].hypot(n[1]).hypot(n[2]);
        if !length.is_finite() {
            return Err("The model exceeds the supported coordinate range.".into());
        }
        if length == 0.0 {
            return Ok(());
        }
        let normal = n.map(|x| (x / length) as f32);
        let origin = *self.origin.get_or_insert(a);
        for p in points {
            let pos = std::array::from_fn(|i| (p[i] - origin[i]) as f32);
            if !pos.iter().all(|x| x.is_finite()) {
                return Err("The model exceeds the supported coordinate range.".into());
            }
            self.scene.indices.push(self.scene.vertices.len() as u32);
            self.scene.vertices.push(Vertex { pos, normal, material, ..Default::default() });
        }
        Ok(())
    }
    fn material(&mut self, color: [f32; 4]) -> u32 {
        let id = self.scene.materials.len() as u32;
        self.scene.materials.push(Material { base: [color[0], color[1], color[2], 1.0], double_sided: true, ..Default::default() });
        id
    }
}

pub(super) fn read(path: &Path) -> Result<Model, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(|e| e.to_string())?.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("This model exceeds the 48 MiB mobile import limit.".into());
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut model = Model::default();
    model.material([0.40, 0.61, 0.82, 1.0]);
    match ext.as_str() {
        "obj" | "stl" => mesh(&mut model, &bytes, &ext)?,
        "step" | "stp" => step(&mut model, &bytes)?,
        "ifc" => ifc(&mut model, &bytes)?,
        _ => return Err("Unsupported 3D format.".into()),
    }
    if model.scene.indices.is_empty() {
        return Err("No supported model surfaces were found.".into());
    }
    model.scene.opaque_count = model.scene.indices.len() as u32;
    model.scene.ambient = [0.26; 3];
    model.scene.lights.push(craft_raster3d::Light {
        kind: 0,
        pos: [0.0; 3],
        dir: [-0.36, -0.48, -0.8],
        color: [0.82; 3],
        cos_inner: 1.0,
        cos_outer: 0.0,
        falloff: 0,
        radius: 1.0,
        falloff_distance: 0.0,
        shadow: -1,
        shadow_darkness: 0.0,
        shadow_diffusion: 0.0,
    });
    Ok(model)
}

fn mesh(model: &mut Model, bytes: &[u8], format: &str) -> Result<(), String> {
    let limits =
        craft_mesh::Limits { max_triangles: MAX_TRIANGLES, max_vertices: MAX_TRIANGLES * 3, max_data_bytes: MAX_BYTES, ..Default::default() };
    let source = if format == "obj" { craft_mesh::obj::read(bytes, &limits, &mut |_| None) } else { craft_mesh::stl::read(bytes, &limits) }
        .map_err(|e| e.to_string())?;
    model.notes.extend(source.warnings.iter().cloned());
    if !source.external.is_empty() {
        model.notes.push("External model assets were not loaded.".into());
    }
    for (i, transform) in source.instances(&limits).map_err(|e| e.to_string())? {
        let element = &source.meshes[i];
        let unified = element.unified();
        for (part, triangles) in element.parts.iter().zip(&unified.parts) {
            let material = part.material.and_then(|m| source.materials.get(m)).map_or(0, |m| model.material(m.base_color));
            for t in triangles {
                let p = t.map(|v| craft_mesh::transform_point(&transform, unified.positions[v as usize]));
                model.triangle(p, material)?;
            }
        }
    }
    Ok(())
}

fn ifc(model: &mut Model, bytes: &[u8]) -> Result<(), String> {
    let result = ifc_lite_processing::process_geometry(bytes);
    if result.stats.total_csg_failures > 0 {
        model.notes.push("Some solid operations could not be completed.".into());
    }
    for mesh in result.meshes {
        let material = model.material(mesh.color);
        let (triangles, tail) = mesh.indices.as_chunks::<3>();
        if !tail.is_empty() {
            return Err("Invalid IFC mesh index.".into());
        }
        for tri in triangles {
            let mut vertices = [[0.0; 3]; 3];
            for (p, &i) in vertices.iter_mut().zip(tri) {
                let at = i as usize * 3;
                let coords = mesh.positions.get(at..at + 3).ok_or("Invalid IFC mesh index.")?;
                *p = std::array::from_fn(|n| mesh.origin[n] + f64::from(coords[n]));
            }
            model.triangle(vertices, material)?;
        }
    }
    Ok(())
}

fn step(model: &mut Model, bytes: &[u8]) -> Result<(), String> {
    use truck_meshalgo::prelude::{MeshedShape, RobustMeshableShape};
    use truck_stepio::r#in::{Table, ruststep};
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let exchange = ruststep::parser::parse(text).map_err(|e| e.to_string())?;
    let mut skipped = 0usize;
    for section in &exchange.data {
        let table = Table::from_data_section(section);
        for shell in table.shell.values() {
            let Ok(body) = table.to_compressed_shell(shell) else {
                skipped += 1;
                continue;
            };
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for p in &body.vertices {
                for (i, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                    min[i] = min[i].min(v);
                    max[i] = max[i].max(v);
                }
            }
            let span = (0..3).map(|i| max[i] - min[i]).fold(0.0f64, f64::max);
            let surface = body.robust_triangulation((span * 0.001).max(0.001));
            skipped += surface.faces.iter().filter(|f| f.surface.is_none()).count();
            let poly = surface.to_polygon();
            for f in poly.tri_faces() {
                let p = f.map(|v| {
                    let p = poly.positions()[v.pos];
                    [p.x, p.y, p.z]
                });
                model.triangle(p, 0)?;
            }
        }
    }
    if skipped > 0 {
        model.notes.push("Some STEP shells or faces could not be tessellated.".into());
    }
    if text.contains("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
        model.notes.push("STEP assembly components are shown in their individual shell coordinates.".into());
    }
    Ok(())
}
