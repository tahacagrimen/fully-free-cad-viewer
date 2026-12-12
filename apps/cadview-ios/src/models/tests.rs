//! Original, self-contained geometry. No linked materials, fonts or textures are required.
use super::{read, render};

#[test]
fn every_format_produces_visible_geometry_that_moves_with_the_camera() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    for (ext, data) in [("obj", OBJ), ("stl", STL), ("ifc", IFC), ("step", STEP), ("stp", STEP)] {
        let path = dir.path().join(format!("part.{ext}"));
        std::fs::write(&path, data)?;
        let mut model = read::read(&path).map_err(|e| format!("{ext}: {e}"))?;
        let a = render(&mut model, [120, 100], 0.7, 0.5, 1.0)?;
        let b = render(&mut model, [120, 100], 1.2, 0.2, 1.2)?;
        assert!(a.pixels.windows(2).any(|p| p[0] != p[1]), "blank {ext}");
        if ext == "ifc" {
            let shades: std::collections::HashSet<_> = a.pixels.iter().filter(|p| p.a() != 0).map(|p| p.to_array()).collect();
            assert!(shades.len() > 1, "flat shading hides the wall geometry");
        }
        assert!(a.pixels != b.pixels, "unchanged {ext}");
    }
    Ok(())
}

#[test]
fn reject_empty_geometry_and_do_not_import_external_files() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("empty.obj");
    std::fs::write(&path, "mtllib outside.mtl\nv 1 2 3\n")?;
    assert!(read::read(&path).is_err());
    Ok(())
}

const STL: &str = "solid slope
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 3 0 0
vertex 0 2 0
endloop
endfacet
endsolid slope
";

const OBJ: &str = "v 0 0 0
v 3 0 0
v 0 2 0
v 0 0 2
f 1 3 2
f 1 2 4
f 2 3 4
f 3 1 4
";

const STEP: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Original CAD Free View test'),'2;1');
FILE_NAME('geometry','2026-12-12T00:00:00',(''),(''),'CAD Free View','CAD Free View','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
#1=CARTESIAN_POINT('',(0.,0.,0.));
#2=CARTESIAN_POINT('',(3.,0.,0.));
#3=CARTESIAN_POINT('',(0.,2.,0.));
#4=DIRECTION('',(0.,0.,1.));
#5=DIRECTION('',(1.,0.,0.));
#6=DIRECTION('',(-0.832050294,0.554700196,0.));
#7=DIRECTION('',(0.,-1.,0.));
#8=AXIS2_PLACEMENT_3D('',#1,#4,#5);
#9=PLANE('',#8);
#10=VERTEX_POINT('',#1);
#11=VERTEX_POINT('',#2);
#12=VERTEX_POINT('',#3);
#13=VECTOR('',#5,1.);
#14=VECTOR('',#6,1.);
#15=VECTOR('',#7,1.);
#16=LINE('',#1,#13);
#17=LINE('',#2,#14);
#18=LINE('',#3,#15);
#19=EDGE_CURVE('',#10,#11,#16,.T.);
#20=EDGE_CURVE('',#11,#12,#17,.T.);
#21=EDGE_CURVE('',#12,#10,#18,.T.);
#22=ORIENTED_EDGE('',*,*,#19,.T.);
#23=ORIENTED_EDGE('',*,*,#20,.T.);
#24=ORIENTED_EDGE('',*,*,#21,.T.);
#25=EDGE_LOOP('',(#22,#23,#24));
#26=FACE_OUTER_BOUND('',#25,.T.);
#27=ADVANCED_FACE('',(#26),#9,.T.);
#28=OPEN_SHELL('',(#27));
#29=SHELL_BASED_SURFACE_MODEL('',(#28));
ENDSEC;
END-ISO-10303-21;
";

const IFC: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Original CAD Free View test'),'2;1');
FILE_NAME('geometry','2026-12-12T00:00:00',(''),(''),'CAD Free View','CAD Free View','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCDIRECTION((0.,0.,1.));
#3=IFCDIRECTION((1.,0.,0.));
#4=IFCAXIS2PLACEMENT3D(#1,#2,#3);
#5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);
#6=IFCLOCALPLACEMENT($,#4);
#7=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,4.,0.7);
#8=IFCEXTRUDEDAREASOLID(#7,#4,#2,2.5);
#9=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#8));
#10=IFCPRODUCTDEFINITIONSHAPE($,$,(#9));
#11=IFCWALL('0000000000000000000001',$,'Single wall',$,$,#6,#10,$,.STANDARD.);
#12=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#13=IFCUNITASSIGNMENT((#12));
#14=IFCPROJECT('0000000000000000000002',$,'Wall',$,$,$,$,(#5),#13);
ENDSEC;
END-ISO-10303-21;
";
