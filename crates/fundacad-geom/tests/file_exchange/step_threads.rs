//! The solids of a STEP file are read on several threads, and what comes out is what one thread makes of it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use fundacad_geom::import::{self, blobstore::BlobStore};
use fundacad_isolated_test::isolated_test as test;
use opencascade::progress::Progress;
use opencascade::xcaf;

const MM: u32 = 345;
const INCH: u32 = 99_001;
const INCH_CONTEXT: &str = "#99001 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) \
     GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#99005)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#99002,#347,#348)) \
     REPRESENTATION_CONTEXT('Inch','3D') );\n\
     #99002 = ( CONVERSION_BASED_UNIT('INCH',#99003) LENGTH_UNIT() NAMED_UNIT(#99004) );\n\
     #99003 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#346);\n\
     #99004 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);\n\
     #99005 = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),#99002,'distance_accuracy_value','');\n";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// inside_out_cube.step without its representation #10 and its solid, each test adds its own.
struct File {
    head: String,
    cube: String,
    added: String,
}

impl File {
    fn new() -> Self {
        let text = std::fs::read_to_string(fixtures().join("inside_out_cube.step")).unwrap().replace('\r', "");
        let at = |what: &str| text.find(what).unwrap();
        let (rep, axis, solid, tail) = (at("#10 = "), at("#11 = "), at("#15 = "), at("#345 = "));
        let end = text.rfind("ENDSEC;").unwrap();
        Self {
            head: [&text[..rep], &text[axis..solid], &text[tail..end], INCH_CONTEXT].concat(),
            cube: text[solid..tail].to_owned(),
            added: String::new(),
        }
    }

    fn add(&mut self, line: impl AsRef<str>) -> &mut Self {
        self.added.push_str(line.as_ref());
        self.added.push('\n');
        self
    }

    /// The cube once more, `size` long, its solid #15 and the rest counted from `from`.
    fn solid(&mut self, from: u32, size: u32) -> u32 {
        let cube = self.cube.replace("10.", &format!("{size}."));
        let mut parts = cube.split('#');
        self.added.push_str(parts.next().unwrap());
        for part in parts {
            let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap();
            let id: u32 = part[..digits].parse().unwrap();
            self.added.push_str(&format!("#{}{}", id + from, &part[digits..]));
        }
        from + 15
    }

    fn solids(&mut self, count: u32) -> Vec<u32> {
        (0..count).map(|i| self.solid(1000 * (i + 1), 10 + i)).collect()
    }

    fn rep(&mut self, id: u32, kind: &str, items: &[u32], context: u32) -> &mut Self {
        let items: String = items.iter().map(|i| format!(",#{i}")).collect();
        self.add(format!("#{id} = {kind}('',(#11{items}),#{context});"))
    }

    /// A product of its own, its ids from `id`, shown by the representation `rep`.
    fn product(&mut self, id: u32, rep: u32) -> &mut Self {
        let (s, d, f, p) = (id + 1, id + 2, id + 3, id + 4);
        self.add(format!(
            "#{id} = SHAPE_DEFINITION_REPRESENTATION(#{s},#{rep});\n\
             #{s} = PRODUCT_DEFINITION_SHAPE('','',#{d});\n#{d} = PRODUCT_DEFINITION('design','',#{f},#9);\n\
             #{f} = PRODUCT_DEFINITION_FORMATION('','',#{p});\n#{p} = PRODUCT('P{id}','P{id}','',(#8));"
        ))
    }

    fn write(&self, name: &str) -> PathBuf {
        let path = scratch().join(format!("{name}.step"));
        let text = [&self.head, self.added.as_str(), "ENDSEC;\nEND-ISO-10303-21;\n"].concat();
        std::fs::write(&path, text).unwrap();
        path
    }
}

const BREP: &str = "ADVANCED_BREP_SHAPE_REPRESENTATION";

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-step-threads-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The thread pools take their size once per process.
fn use_threads(count: &str) {
    std::env::set_var("FUNDACAD_THREADS", count);
    fundacad_geom::par::configure_occt();
}

/// The whole reply, the hash of the stored body with it.
fn read(path: &Path) -> Result<String, String> {
    let store = BlobStore::open(path.parent().unwrap()).unwrap();
    let out = import::import_geometry(path.to_str().unwrap(), "step", &store)?;
    Ok(serde_json::to_string(&out).unwrap())
}

const ALONE: &str = "FUNDACAD_STEP_READ_ALONE";

#[core::prelude::v1::test]
fn reads_one_file_on_one_thread_for_the_others() {
    if let Some(path) = std::env::var_os(ALONE).map(PathBuf::from) {
        use_threads("1");
        std::fs::write(path.with_extension("alone"), format!("{:?}", read(&path))).unwrap();
    }
}

/// What a process of its own with one thread reads.
fn read_alone(path: &Path) -> String {
    let (_, module) = module_path!().split_once("::").unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("{module}::reads_one_file_on_one_thread_for_the_others")])
        .env(ALONE, path)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::read_to_string(path.with_extension("alone")).unwrap()
}

fn same_on_any_thread_count(path: &Path) -> Result<String, String> {
    let alone = read_alone(path);
    use_threads("8");
    for run in 0..9 {
        assert_eq!(format!("{:?}", read(path)), alone, "{}, run {run}", path.display());
    }
    read(path)
}

/// The solids given to other threads, and those the result has from there.
fn ahead(path: &Path) -> (usize, usize) {
    use_threads("8");
    let go = Progress::new(|| false);
    xcaf::read_step_assembly_with(path, &go.start(), &go.start()).unwrap().ahead
}

fn bodies(reply: &Result<String, String>) -> usize {
    let reply: serde_json::Value = serde_json::from_str(reply.as_ref().unwrap()).unwrap();
    reply["parts"].as_array().unwrap().len()
}

#[test]
fn solids_of_one_part_come_out_in_their_order() {
    let mut file = File::new();
    let solids = file.solids(40);
    file.rep(10, BREP, &solids, MM);
    let path = file.write("flat");
    assert_eq!(bodies(&same_on_any_thread_count(&path)), 40);

    assert_eq!(ahead(&path), (40, 40));
}

#[test]
fn products_behind_a_relationship_keep_their_own_unit() {
    let mut file = File::new();
    let solids = file.solids(6);
    file.rep(10, "SHAPE_REPRESENTATION", &[], MM);
    file.add("#90000 = SHAPE_REPRESENTATION_RELATIONSHIP('','',#10,#91000);");
    for (i, &solid) in solids.iter().enumerate() {
        let (rep, own, context) = (91_000 + i as u32, 92_000 + i as u32, [MM, INCH][i % 2]);
        file.rep(rep, BREP, &[solid], context);
        if i > 0 {
            file.rep(own, "SHAPE_REPRESENTATION", &[], context)
                .product(93_000 + 10 * i as u32, own)
                .add(format!("#{} = SHAPE_REPRESENTATION_RELATIONSHIP('','',#{own},#{rep});", 94_000 + i));
        }
    }
    assert_eq!(bodies(&same_on_any_thread_count(&file.write("products"))), 6);
}

#[test]
fn solids_listed_twice_or_sharing_a_shell_are_read_as_before() {
    let mut file = File::new();
    let mut solids = file.solids(6);
    // Two solids on one shell, one in two units, one again under an aspect of its product.
    file.add("#90001 = MANIFOLD_SOLID_BREP('shared',#1016);");
    solids.push(90_001);
    file.rep(10, BREP, &solids, MM)
        .rep(90_002, BREP, &[solids[2]], INCH)
        .product(90_010, 90_002)
        .rep(90_003, BREP, &[solids[3]], MM)
        .add("#90004 = SHAPE_ASPECT('','',#4,.F.);\n#90005 = PROPERTY_DEFINITION('','',#90004);")
        .add("#90006 = SHAPE_DEFINITION_REPRESENTATION(#90005,#90003);");
    let path = file.write("twice");
    same_on_any_thread_count(&path).unwrap();
    assert_eq!(ahead(&path), (4, 4), "no solid is read twice");
}

#[test]
fn solids_that_share_faces_in_shells_of_their_own_are_read_once() {
    let mut file = File::new();
    let mut solids = file.solids(4);
    let shell = file.added.lines().find(|l| l.starts_with("#1016 ")).unwrap().replace("#1016 ", "#90002 ");
    file.add(shell).add("#90001 = MANIFOLD_SOLID_BREP('shared',#90002);");
    solids.push(90_001);
    file.rep(10, BREP, &solids, MM);
    let path = file.write("faces");
    same_on_any_thread_count(&path).unwrap();
    assert_eq!(ahead(&path), (3, 3));
}

#[test]
fn many_products_on_one_much_related_shape_are_left_to_one_thread() {
    let mut file = File::new();
    let solids = file.solids(4);
    file.rep(10, BREP, &solids, MM);
    for i in 0..300 {
        file.product(1_000_000 + 5 * i, 10).rep(2_000_000 + i, "SHAPE_REPRESENTATION", &[], MM).add(format!(
            "#{} = SHAPE_REPRESENTATION_RELATIONSHIP('','',#10,#{});",
            3_000_000 + i,
            2_000_000 + i
        ));
    }
    assert_eq!(ahead(&file.write("related")), (0, 0), "300 products by 300 relationships were followed");
}

#[test]
fn mapped_solids_and_surface_models_are_read_as_before() {
    let mut file = File::new();
    let solids = file.solids(6);
    file.rep(90_001, BREP, &solids[..3], MM)
        .add("#90002 = REPRESENTATION_MAP(#11,#90001);\n#90003 = MAPPED_ITEM('',#90002,#11);")
        .add("#90004 = SHELL_BASED_SURFACE_MODEL('',(#4016));\n#90005 = SHELL_BASED_SURFACE_MODEL('',(#5016));")
        .rep(10, "SHAPE_REPRESENTATION", &[90_003, solids[5]], MM)
        .rep(90_006, "MANIFOLD_SURFACE_SHAPE_REPRESENTATION", &[90_004, 90_005], MM)
        .product(90_010, 90_006);
    same_on_any_thread_count(&file.write("mapped")).unwrap();

    let mut file = File::new();
    file.solids(3);
    file.add("#90004 = SHELL_BASED_SURFACE_MODEL('',(#1016,#2016));\n#90005 = SHELL_BASED_SURFACE_MODEL('',(#3016));")
        .rep(10, "NON_MANIFOLD_SURFACE_SHAPE_REPRESENTATION", &[90_004, 90_005], MM);
    same_on_any_thread_count(&file.write("non_manifold")).unwrap();
}

#[test]
fn a_solid_that_cannot_be_built_leaves_the_others_as_they_were() {
    let mut file = File::new();
    let mut solids = file.solids(5);
    file.add("#90001 = MANIFOLD_SOLID_BREP('empty',#90002);\n#90002 = CLOSED_SHELL('',());");
    file.add("#90003 = MANIFOLD_SOLID_BREP('none',$);");
    solids.insert(2, 90_001);
    solids.insert(4, 90_003);
    file.rep(10, BREP, &solids, MM);
    same_on_any_thread_count(&file.write("unbuildable")).unwrap();
}

#[test]
fn every_step_fixture_reads_the_same_on_many_threads() {
    let mut count = 0;
    for entry in std::fs::read_dir(fixtures()).unwrap() {
        let from = entry.unwrap().path();
        if from.extension().is_some_and(|e| e == "step") {
            let path = scratch().join(from.file_name().unwrap());
            std::fs::copy(&from, &path).unwrap();
            let _ = same_on_any_thread_count(&path);
            count += 1;
        }
    }
    assert!(count >= 12, "{count} fixtures");
}

#[test]
fn a_cancel_while_the_threads_read_stops_all_of_them() {
    let mut file = File::new();
    let solids = file.solids(40);
    file.rep(10, BREP, &solids, MM);
    let path = file.write("cancel");
    use_threads("8");
    let whole = read(&path);
    let transfer_until = |stop_at: u32| {
        let polls = Arc::new(AtomicU32::new(0));
        let seen = polls.clone();
        let transfer = Progress::new(move || seen.fetch_add(1, Ordering::Relaxed) + 1 >= stop_at);
        let got = xcaf::read_step_assembly_with(&path, &Progress::new(|| false).start(), &transfer.start());
        (got.map(|a| a.leaves.len()).map_err(|e| e.to_string()), polls.load(Ordering::Relaxed))
    };
    let (stopped, polls) = transfer_until(1);
    assert!(stopped.is_err_and(|e| e.contains("cancelled")));
    assert_eq!(polls, 1, "an already cancelled transfer must stop before planning jobs");
    let (_, all) = transfer_until(u32::MAX);
    for part in 0..10 {
        let (stopped, _) = transfer_until(1 + all * part / 20);
        assert!(stopped.as_ref().is_err_and(|e| e.contains("cancelled")), "{part}: {stopped:?}");
    }
    assert_eq!(read(&path), whole, "a cancelled read leaves the reader usable");
}
