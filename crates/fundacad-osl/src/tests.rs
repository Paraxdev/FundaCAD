use super::*;

type X = [f32; 3];

/// Where a script is drawn: P, N, I, Uv and how wide a sample is, then what its wired inputs hold.
#[derive(Clone, Default)]
struct At {
    globals: [X; 5],
    wired: Vec<(usize, X)>,
}

fn rough(p: X, w: f32) -> f32 {
    let v = (p[0] * 1.7 + 0.3).sin() * (p[1] * 2.3 + 1.1).cos() + (p[2] * 1.3 + w).sin();
    v * 0.25 + 0.5
}

fn draw(f: &Flat, at: &At) -> Vec<X> {
    let mut v: Vec<X> = vec![];
    for s in &f.steps {
        let r = |i: usize| v[i];
        let out = match *s {
            Step::Const(k) => k,
            Step::Global(g) => at.globals[g as usize],
            Step::Input(i) => at.wired.iter().find(|w| w.0 == i).map_or([0.0; 3], |w| w.1),
            Step::One(o, a) => flat::one(o, r(a)),
            Step::Two(o, a, b) => flat::two(o, r(a), r(b)),
            Step::Scale(a, f, k) => std::array::from_fn(|i| r(a)[i] * f + k[i]),
            Step::Weigh(a, k) => [(0..3).map(|i| r(a)[i] * k[i]).sum(); 3],
            Step::Join(a, b, c) => [r(a)[0], r(b)[0], r(c)[0]],
            Step::Mix(a, b, t) => std::array::from_fn(|i| r(a)[i] + (r(b)[i] - r(a)[i]) * r(t)[i]),
            Step::Pick(a, b, c) => r(if r(c)[0] > 0.5 { b } else { a }),
            Step::Noise(a, w) => [rough(r(a), w.map_or(0.0, |w| r(w)[0])); 3],
            Step::Hash(a) => {
                let c = r(a).map(|x| (x + 0.001).floor());
                [0.0, 0.3, 0.7].map(|k| (c[0] * 0.137 + c[1] * 0.291 + c[2] * 0.573 + k).rem_euclid(1.0))
            }
        };
        v.push(out);
    }
    f.outputs.iter().map(|o| v[*o]).collect()
}

fn at(p: X) -> At {
    At { globals: [p, [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [p[0], p[1], 0.0], [0.5; 3]], wired: vec![] }
}

/// The first output of a shader whose statements are `body`, with `P` at `p`.
fn at_p(body: &str, p: X) -> X {
    let s = format!("shader s(output color o = 0) {{ {body} }}");
    let s = Script::read(&s).unwrap_or_else(|e| panic!("{body}: {e}"));
    draw(&s.flat(&|_| Given::Default).unwrap(), &at(p))[0]
}

fn num(e: &str) -> f32 {
    at_p(&format!("o = {e};"), [0.25, 2.0, -3.0])[0]
}

fn close(got: X, want: X, what: &str) {
    assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3), "{what}: {got:?}, not {want:?}");
}

fn why(source: &str) -> (u32, &'static str, String) {
    let e = Script::read(source).expect_err(source);
    let (kind, a, _) = e.why.parts();
    (e.line, kind, a.to_string())
}

#[test]
fn numbers_come_out_as_the_language_says() {
    for (e, want) in [
        ("1 + 2 * 3", 7.0),
        ("(1 + 2) * 3", 9.0),
        ("7 / 2", 3.0),
        ("-7 / 2", -3.0),
        ("7 % 3", 1.0),
        ("-7 % 3", -1.0),
        ("7 / 2.0", 3.5),
        ("1 / 0.0", 0.0),
        ("(int) -2.7", -2.0),
        ("1 << 4 | 3", 19.0),
        ("~5 & 0xff", 250.0),
        ("5 ^ 1", 4.0),
        ("3 > 2 && 2 >= 2 && !(1 != 1)", 1.0),
        ("2 < 1 || 0", 0.0),
        ("1 ? 4 : 5", 4.0),
        ("mod(-1, 3.0)", 2.0),
        ("fmod(-1.0, 3.0)", -1.0),
        ("pow(-2, 3)", -8.0),
        ("pow(2, 0.5)", 1.41421),
        ("exp(1)", 2.71828),
        ("log(8, 2)", 3.0),
        ("log2(8)", 3.0),
        ("atan2(1, 1)", 0.785398),
        ("acos(0)", 1.570796),
        ("asin(-1)", -1.570796),
        ("tanh(0.5)", 0.462117),
        ("cbrt(-27)", -3.0),
        ("smoothstep(0, 2, 0.5)", 0.15625),
        ("step(0.5, 0.5)", 1.0),
        ("clamp(4, 0, 3)", 3.0),
        ("mix(2, 4, 0.25)", 2.5),
        ("length(vector(3, 4, 0))", 5.0),
        ("distance(point(0), point(0, 3, 4))", 5.0),
        ("distance(point(0), point(10, 0, 0), point(5, 2, 0))", 2.0),
        ("dot(vector(1, 2, 3), 2)", 12.0),
        ("cross(vector(1, 0, 0), vector(0, 1, 0))[2]", 1.0),
        ("hypot(3, 4)", 5.0),
        ("luminance(color(1))", 1.0),
        ("radians(180)", std::f32::consts::PI),
        ("select(1, 2, 0)", 1.0),
        ("determinant(matrix(2))", 16.0),
        ("spline(\"linear\", 0.75, 0, 0, 10, 20, 20)", 15.0),
        ("spline(\"catmull-rom\", 0.5, 0, 1, 2, 3)", 1.5),
        ("raytype(\"camera\")", 1.0),
        ("M_PI", std::f32::consts::PI),
    ] {
        let got = num(e);
        assert!((got - want).abs() < 1e-3, "{e} is {got}, not {want}");
    }
}

#[test]
fn what_depends_on_the_place_comes_out_as_what_is_known_does() {
    // The same sums with numbers known and with the place's, which holds them.
    for e in [
        "x * y - z / y",
        "mod(z, y) + fmod(z, y)",
        "x < y ? z : x",
        "(x <= 0.25) + (y == 2) * 2 + (z != -3) * 4 + !x * 8",
        "atan2(z, y) + asin(x) + sinh(x)",
        "pow(y, x) + pow(z, 3) + exp(x) + log(y)",
        "smoothstep(z, y, x) + linearstep(z, y, x) + step(y, x)",
        "((int) z) % 2 + ((int) (y * 3)) / 4",
        "sign(z) + round(x) + trunc(z * x) + ceil(x)",
        "refract(normalize(vector(x, y, z)), vector(0, 0, 1), 0.7)[0]",
        "transformc(\"rgb\", \"hsv\", color(x, y, 0.5))[1] + transformc(\"hsl\", \"rgb\", color(x, 0.5, 0.3))[2]",
        "transformc(\"rgb\", \"hsl\", color(x, 0.7, 0.5))[0]",
        "rotate(point(x, y, z), 0.6, point(1, 0, 0), point(1, 2, 5))[1]",
        "transform(matrix(1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 3, 0, 4, 5, 6, 1), point(x, y, z))[1]",
        "spline(\"bezier\", x, 0, y, z, 1, 2, 3, 4)",
        "min(x, y) * max(y, z) + clamp(z, x, y) + abs(z) + mix(x, y, x)",
    ] {
        let known = at_p(&format!("float x = 0.25, y = 2, z = -3; o = {e};"), [0.0; 3])[0];
        let placed = at_p(&format!("float x = P[0], y = P[1], z = P[2]; o = {e};"), [0.25, 2.0, -3.0])[0];
        assert!((known - placed).abs() < 1e-3, "{e} is {placed}, not {known}");
    }
}

#[test]
fn branches_draw_both_ways() {
    let body = "color c = color(1, 0, 0); float n = 0;
        if (P[0] > 0) { c = color(0, 1, 0); n = 2; if (P[1] > 0) n += 1; else { n = 5; c[2] = 1; } }
        else if (P[0] < -1) n = 7;
        o = c * n;";
    close(at_p(body, [1.0, 1.0, 0.0]), [0.0, 3.0, 0.0], "both");
    close(at_p(body, [1.0, -1.0, 0.0]), [0.0, 5.0, 5.0], "the inner else");
    close(at_p(body, [-0.5, 1.0, 0.0]), [0.0, 0.0, 0.0], "neither");
    close(at_p(body, [-2.0, 1.0, 0.0]), [7.0, 0.0, 0.0], "the outer else");
}

#[test]
fn loops_end_where_the_script_ends_them() {
    let sum = "float s = 0; for (int i = 0; i < 5; i++) { if (i == 1) continue; if (i == 4) break; s += i; } o = s;";
    close(at_p(sum, [0.0; 3]), [5.0; 3], "2 and 3");
    // The end depends on the place.
    let steps = "int n = 0; float x = P[0]; while (x < 10 && n < 20) { x *= 2; n += 1; } o = color(n, x, 0);";
    close(at_p(steps, [1.0, 0.0, 0.0]), [4.0, 16.0, 0.0], "four doublings");
    close(at_p(steps, [30.0, 0.0, 0.0]), [0.0, 30.0, 0.0], "none");
    close(at_p(steps, [0.0, 0.0, 0.0]), [20.0, 0.0, 0.0], "all of them");
    let first = "int k = -1; for (int i = 0; i < 6; ++i) { if (P[0] < i) { k = i; break; } } o = k;";
    close(at_p(first, [2.5, 0.0, 0.0]), [3.0; 3], "the first above");
    close(at_p(first, [9.0, 0.0, 0.0]), [-1.0; 3], "none above");
    let once = "int n = 0; do { n++; if (P[0] > 0) continue; n += 10; } while (n < 2); o = n;";
    close(at_p(once, [1.0, 0.0, 0.0]), [2.0; 3], "twice round");
    close(at_p(once, [-1.0, 0.0, 0.0]), [11.0; 3], "once round");
}

#[test]
fn functions_return_early_and_write_back() {
    let s = "
        struct Two { float a; color c; };
        float pick(float x) { if (x > 1) return 1; for (int i = 0; i < 3; i++) if (x * 4 < i) return 10 + i; return x; }
        float pick(color c) { return c[0] + 100; }
        void both(float x, output float up, output Two t) { up = x + 1; t.a = up * 2; t.c[1] = 3; }
        shader s(output color o = 0, output float q = 0) {
            float up = 0; Two t = {1, color(0)};
            both(P[0], up, t);
            float list[3] = {1, 2, 3};
            list[1] = up;
            int i = P[1] > 0;
            list[i + 1] += 5;
            o = color(pick(P[0]), t.a, t.c[1]);
            q = pick(color(2)) + list[0] * 1000 + list[1] * 10 + list[2];
        }";
    let s = Script::read(s).unwrap();
    let f = s.flat(&|_| Given::Default).unwrap();
    let got = draw(&f, &at([0.3, 1.0, 0.0]));
    close(got[0], [12.0, 2.6, 3.0], "returned in the loop");
    close(got[1], [102.0 + 1000.0 + 13.0 + 8.0; 3], "the overload and the array");
    let got = draw(&f, &at([2.0, -1.0, 0.0]));
    close(got[0], [1.0, 6.0, 3.0], "returned first");
    close(got[1], [102.0 + 1000.0 + 80.0 + 3.0; 3], "the other item");
    close(draw(&f, &at([0.6, 1.0, 0.0]))[0], [0.6, 3.2, 3.0], "returned last");
}

#[test]
fn noise_gives_as_many_numbers_as_are_wanted() {
    let p = [0.4, 0.7, 1.9];
    let one = at_p("float n = noise(P); o = n;", p);
    close(one, [rough(p, 0.0); 3], "one");
    let three = at_p("color n = noise(P); o = n;", p);
    assert!(three[0] == one[0] && three[1] != three[0] && three[2] != three[1]);
    close(at_p("o = (float) snoise(P * 2, 3.0);", p), [rough(p.map(|x| x * 2.0), 3.0) * 2.0 - 1.0; 3], "signed");
    close(at_p("o = (float) noise(\"uperlin\", P);", p), one, "by name");
    let cell = |p| at_p("color c = cellnoise(P); o = c;", p);
    assert_eq!(cell(p), cell([0.9, 0.1, 1.1]));
    assert_ne!(cell(p), cell([1.4, 0.7, 1.9]));
    let turned = |t: f32| at_p(&format!("o = (color) cellnoise(P, {t:?});"), p);
    assert!(turned(1.0) == turned(1.5) && turned(1.0) != turned(2.0));
}

#[test]
fn inputs_and_outputs_carry_their_labels_and_ranges() {
    let s = "
        #define SIZE 4
        shader brickWall [[ string help = \"walls\" ]] (
            float baseScale = SIZE * 0.5 [[ float min = 0.1, float max = 10 ]],
            int rows = 3 [[ string label = \"Rows up\" ]],
            int round_off = 1 [[ string widget = \"checkBox\" ]],
            color tint = color(1, 0.5, 0),
            point at = P,
            string mode = \"plain\",
            float list[2] = {1, 2},
            output closure color BSDF = 0,
            output float Mask = 0,
            output vector way = 0 [[ string label = \"Way\" ]])
        { Mask = baseScale * rows + round_off + list[1]; way = at; if (mode == \"plain\") Mask += tint[1]; }";
    let s = Script::read(s).unwrap();
    assert_eq!(s.name, "brickWall");
    let names: Vec<_> = s.inputs.iter().map(|i| (&*i.name, &*i.label, i.kind)).collect();
    assert_eq!(
        names,
        [
            ("baseScale", "Base scale", Kind::Float),
            ("rows", "Rows up", Kind::Int),
            ("round_off", "Round off", Kind::Bool),
            ("tint", "Tint", Kind::Color),
            ("at", "At", Kind::Point),
        ]
    );
    let first = &s.inputs[0];
    assert_eq!((first.default, first.min, first.max), (Some([2.0; 3]), Some(0.1), Some(10.0)));
    assert_eq!((s.inputs[3].default, s.inputs[4].default), (Some([1.0, 0.5, 0.0]), None));
    let outs: Vec<_> = s.outputs.iter().map(|o| (&*o.name, &*o.label, o.kind)).collect();
    assert_eq!(outs, [("Mask", "Mask", Kind::Float), ("way", "Way", Kind::Vector)]);

    let own = draw(&s.flat(&|_| Given::Default).unwrap(), &at([1.0, 2.0, 3.0]));
    close(own[0], [2.0 * 3.0 + 1.0 + 2.0 + 0.5; 3], "its own numbers");
    close(own[1], [1.0, 2.0, 3.0], "P when nothing is wired");
    let given = |n: &str| match n {
        "rows" => Given::Known([5.0; 3]),
        "round_off" => Given::Known([0.0; 3]),
        "at" | "baseScale" => Given::Wired,
        _ => Given::Default,
    };
    let here = At { wired: vec![(0, [3.0; 3]), (4, [7.0, 8.0, 9.0])], ..at([0.0; 3]) };
    let got = draw(&s.flat(&given).unwrap(), &here);
    close(got[0], [15.0 + 2.0 + 0.5; 3], "what it is given");
    close(got[1], [7.0, 8.0, 9.0], "what is wired");
}

#[test]
fn a_wired_input_tells_the_script_so_and_drives_a_loop() {
    let s = "shader s(int n = 3, float f = 0, output float o = 0) {
        for (int i = 0; i < min(n, 8); i++) o += 1; if (isconnected(f)) o += 100; }";
    let s = Script::read(s).unwrap();
    assert_eq!(s.flat(&|_| Given::Default).unwrap().steps, [Step::Const([3.0; 3])]);
    let f = s.flat(&|_| Given::Wired).unwrap();
    for (n, want) in [(0.0, 100.0), (5.2, 105.0), (50.0, 108.0)] {
        close(draw(&f, &At { wired: vec![(0, [n; 3])], ..at([0.0; 3]) })[0], [want; 3], "wired");
    }
}

#[test]
fn what_is_known_leaves_no_steps() {
    let steps = |body: &str| {
        let s = Script::read(&format!("shader s(output color o = 0) {{ {body} }}")).unwrap();
        s.flat(&|_| Given::Default).unwrap().steps.len()
    };
    assert_eq!(steps("o = color(\"hsv\", 0.3, 1, 1) * matrix(1)[0][0];"), 1);
    assert_eq!(steps("o = P;"), 1);
    assert_eq!(steps("o = color(P[0], P[1], P[2]) * 1 + 0;"), 1);
    assert_eq!(steps("point p = P * 2; p = p * 3 + 1; o = p * 0.5;"), 2);
    assert_eq!(steps("o = clamp(P, 0, 1);"), 2);
    // Two octaves share what they read.
    assert_eq!(steps("float a = noise(P), b = noise(P); o = a + b;"), 3);
}

#[test]
fn what_cannot_be_drawn_is_told_with_its_line() {
    let s = |body: &str| format!("shader s(output color o = 0)\n{{\n{body}\n}}");
    for (source, want) in [
        (s("o = texture(\"a.png\", u, v);"), (3, "texture", "texture")),
        (s("\no = Dx(P);"), (4, "unsupported", "Dx")),
        (s("closure color c = diffuse(N);"), (3, "closure", "closure color")),
        (s("o = nothing;"), (3, "unknown", "nothing")),
        (s("o = nothing(1);"), (3, "unknown", "nothing")),
        (s("o = sin(1, 2);"), (3, "arguments", "sin")),
        (s("o = transform(\"camera\", P);"), (3, "unsupported", "\"camera\"")),
        (s("while (1) o += P[0];"), (3, "long", "")),
        (s("float x = P[0]; while (x < 9) x += P[1];"), (3, "endless", "")),
        (s("int i = P[0]; o = i ^ 3;"), (3, "constant", "^")),
        (s("int i = P[0]; o = i & 5;"), (3, "constant", "&")),
        ("shader s(output closure color c = 0) { }".into(), (1, "noOutputs", "")),
        ("float f() { return 1; }".into(), (1, "noShader", "")),
    ] {
        let got = why(&source);
        assert_eq!((got.0, got.1, &*got.2), want, "{source}");
    }
    assert_eq!(why(&s("o = 1 + ;")).0, 3);
    assert_eq!(why(&s("float x = 1\no = x;")).1, "expected");
    assert!(Script::read("").is_err());
    assert!(Script::read(&s("float f = f;")).is_err());
    let calls = "float f(float x) { return f(x + 1); } shader s(output float o = 0) { o = f(1); }";
    assert_eq!(why(calls).1, "long");
    let deep = format!("shader s(output float o = 0) {{ o = {}1{}; }}", "(".repeat(5000), ")".repeat(5000));
    assert!(Script::read(&deep).is_err());
}

#[test]
fn bits_of_a_number_that_differs_over_the_place_are_told_apart() {
    for x in [-3, -1, 0, 1, 2, 5, 6, 7] {
        for (e, want) in [
            ("i & 1", x & 1),
            ("2 & i", x & 2),
            ("i & 3", x & 3),
            ("i >> 1", x >> 1),
            ("i << 2", x << 2),
            ("(i > 0) ^ (i > 5)", i32::from(x > 0 && x <= 5)),
        ] {
            close(
                at_p(&format!("int i = P[0]; o = {e};"), [x as f32, 0.0, 0.0]),
                [want as f32; 3],
                &format!("{e} of {x}"),
            );
        }
    }
}

#[test]
fn a_function_may_stand_inside_another() {
    let s = "color twice(color c) { float two() { return 2; } return c * two(); }
        shader s(output color o = 0) { void more(output color c, float by) { c += by; } o = twice(P); more(o, 1); }";
    let f = Script::read(s).unwrap().flat(&|_| Given::Default).unwrap();
    close(draw(&f, &at([1.0, 2.0, 3.0]))[0], [3.0, 5.0, 7.0], "both");
    // It sees and writes what is around where it stands, not what is around the call.
    let s = "float k = 1;
        float add(float x) { o += x * k; return o; }
        float twice(float x) { float k = 100; return add(x) + add(x); }
        k = P[1]; o = twice(3) + o;";
    close(at_p(s, [0.0, 2.0, 0.0]), [6.0 + 12.0 + 12.0; 3], "around it");
}

#[test]
fn the_names_of_inputs_stay_clear_of_the_hosts() {
    let s = Script::read(
        "shader s(float code = 0, float a = 0, float aColor = 0, float code_ = 0, output color o = 0) { o = a; }",
    );
    assert_eq!(s.unwrap().keys(&["code", "unit"], &["Color"]), ["code_", "a", "aColor_", "code__"]);
}

#[test]
fn a_script_can_be_read_on_another_thread() {
    fn sent<T: Send + Sync + 'static>() {}
    sent::<Script>();
    sent::<Flat>();
}

#[test]
fn a_file_made_to_run_out_of_room_is_refused_quickly() {
    let started = std::time::Instant::now();
    let shader = |body: &str| format!("shader s(output float o = 0) {{ {body} }}");
    let doubled: String = (1..40).map(|i| format!("#define a{i} a{k} a{k} a{k} a{k}\n", k = i - 1)).collect();
    let structs: String = (1..1000).map(|i| format!("struct s{i} {{ s{k} a; }};\n", k = i - 1)).collect();
    let wide: String = (1..30).map(|i| format!("struct s{i} {{ s{k} a, b; }};\n", k = i - 1)).collect();
    let fields: String = (1..6).map(|i| format!("struct s{i} {{ s{k} a[4096]; }};\n", k = i - 1)).collect();
    let mut chains = "1".to_string();
    for _ in 0..16 {
        chains = format!("({chains}{})", "+1".repeat(119));
    }
    let nested = |n: usize| format!("{}{}", "{".repeat(n), "}".repeat(n));
    for (what, source) in [
        ("commas", shader(&format!("o = 1{};", ", 1".repeat(20_000)))),
        (
            "macro arguments",
            format!("#define f(x) x\n{}", shader(&format!("o = {}1{};", "f(".repeat(2000), ")".repeat(2000)))),
        ),
        ("empty macros", format!("#define a0\n{doubled}{}", shader("a39 o = 1;"))),
        ("nested structs", format!("struct s0 {{ float x; }};\n{structs}{}", shader("s999 a;"))),
        ("doubled structs", format!("struct s0 {{ float x; }};\n{wide}{}", shader("s29 a;"))),
        (
            "long arrays",
            format!(
                "struct s0 {{ float x; }};\n{fields}{}",
                shader("s5 a, b; if (P[0] > 0) a = b; o = a.a[1].a[1].a[1].a[1].a[1].x;")
            ),
        ),
        ("sums in brackets", shader(&format!("o = {chains};"))),
        ("a growing text", shader("string s = \"ab\"; for (int i = 0; i < 100; i++) s = concat(s, s); o = 1;")),
        ("a text added to", shader("string s = \"ab\"; for (int i = 0; i < 100; i++) s = s + s; o = 1;")),
        ("texts side by side", shader(&format!("string s = {};", "\"abcdefgh\" ".repeat(9000)))),
        ("blocks", shader(&nested(5000))),
        ("minus signs", shader(&format!("o = {}1;", "- ".repeat(5000)))),
        ("calls", shader(&format!("o = {}1{};", "sin(".repeat(5000), ")".repeat(5000)))),
        ("casts", shader(&format!("o = {}1;", "(float) ".repeat(5000)))),
        (
            "writes to a long array",
            shader("float a[4096]; for (int i = 0; i < 1000000; i++) a[i % 4096] = i; o = a[0];"),
        ),
        ("a whole book", " ".repeat(MAX_SOURCE + 1)),
        ("an #if past the end", format!("#if -(-9223372036854775807 - 1)\n#endif\n{}", shader("o = nothing;"))),
    ] {
        assert!(Script::read(&source).is_err(), "{what} is read");
    }
    assert!(started.elapsed().as_secs() < 60, "took {:?}", started.elapsed());
    // What people write by hand is far from any of that.
    for body in [
        nested(110),
        format!("{} o = 1;", (0..110).map(|i| format!("if (P[0] < {i}) o = {i}; else ")).collect::<String>()),
        format!("o = {}1{};", "(".repeat(100), ")".repeat(100)),
        format!("o = 1{};", " + P[0]".repeat(200)),
    ] {
        Script::read(&shader(&body)).unwrap_or_else(|e| panic!("{body}: {e}"));
    }
}

#[test]
fn a_script_is_read_where_next_to_no_room_is_left() {
    let body = format!("o = {}P[0]{};", "(".repeat(120), ")".repeat(120));
    let source = format!("shader s(output float o = 0) {{ {body} }}");
    let small = std::thread::Builder::new().stack_size(128 << 10);
    let read = small.spawn(move || Script::read(&source).map(|s| s.flat(&|_| Given::Default).is_ok()));
    assert_eq!(read.unwrap().join().unwrap(), Ok(true));
}

#[test]
fn only_the_side_that_is_come_to_writes() {
    let p = |x| [x, 0.0, 0.0];
    let and = "int n = 0; int hit = P[0] > 1 && ++n > 0; o = color(n, hit, 0);";
    close(at_p(and, p(2.0)), [1.0, 1.0, 0.0], "and, come to");
    close(at_p(and, p(0.0)), [0.0; 3], "and, not come to");
    let or = "int n = 0; int hit = P[0] > 1 || ++n > 0; o = color(n, hit, 0);";
    close(at_p(or, p(2.0)), [0.0, 1.0, 0.0], "or, not come to");
    close(at_p(or, p(0.0)), [1.0, 1.0, 0.0], "or, come to");
    let pick = "int n = 0; int k = P[0] > 1 ? (n += 1) : (n += 10); o = color(n, k, 0);";
    close(at_p(pick, p(2.0)), [1.0, 1.0, 0.0], "the first");
    close(at_p(pick, p(0.0)), [10.0, 10.0, 0.0], "the second");
    let call = "int n = 0; float f(float x) { n += 3; if (x > 5) return 7; n += 1; return 2; }
        float k = P[0] > 1 ? f(P[0]) : 0; o = color(n, k, 0);";
    close(at_p(call, p(9.0)), [3.0, 7.0, 0.0], "a call that ends early");
    close(at_p(call, p(2.0)), [4.0, 2.0, 0.0], "a call");
    close(at_p(call, p(0.0)), [0.0; 3], "no call");
}

#[test]
fn whole_numbers_are_as_exact_as_in_any_program() {
    let whole = |e: &str| num(e) as f64;
    for (e, want) in [
        ("(1 * 1103515245 + 12345) & 255", ((1103515245i64 + 12345) & 255) as f64),
        (
            "(12345 * 1103515245 + 12345) / 65536 % 32768",
            f64::from(12345i32.wrapping_mul(1103515245).wrapping_add(12345) / 65536 % 32768),
        ),
        ("16777217 - 16777216", 1.0),
        ("2147483647 + 1 < 0", 1.0),
        ("16777217 == 16777216", 0.0),
        ("-(16777217) + 16777218", 1.0),
        ("~0x7ffffffe & 15", 1.0),
        ("(0x7fffffff >> 20) + (1 << 30 >> 28)", 2047.0 + 4.0),
        ("0xffffffff", -1.0),
        ("abs(-16777217) % 10", 7.0),
        ("fmod(16777217, 10)", 7.0),
        ("mod(-16777217, 10)", 3.0),
        ("16777217 / 2147483647.0 > 0.0078", 1.0),
        ("(int) 3e9 == 2147483647", 1.0),
        ("5 / 0 + 5 % 0", 0.0),
        ("!16777217", 0.0),
        ("16777217 > 2 && 1", 1.0),
    ] {
        assert_eq!(whole(e), want, "{e}");
    }
    let held = "int seed = 7; for (int i = 0; i < 9; i++) seed = seed * 1103515245 + 12345; int a[2]; a[1] = seed;
        o = (a[1] >> 16) & 0x7fff;";
    let want = (0..9).fold(7i32, |s, _| s.wrapping_mul(1103515245).wrapping_add(12345)) >> 16 & 0x7fff;
    close(at_p(held, [0.0; 3]), [want as f32; 3], "a row of them");
    // What the place decides cannot be that exact, so it is not drawn as something else.
    let s = |body: &str| format!("shader s(output color o = 0)\n{{\nint i = P[0];\n{body}\n}}");
    let refused = (4, "unsupported", "1103515245".to_string());
    assert_eq!(why(&s("o = i * 1103515245;")), refused);
    assert_eq!(why(&s("int k = i > 2 ? 1103515245 : 1; o = k;")), refused);
    assert!(Script::read(&s("o = i < 2147483647; float f = 1103515245; o = f * P[0];")).is_ok());
}

#[test]
fn powers_keep_the_sign_a_whole_exponent_gives() {
    for (e, want) in [
        ("pow(-2, 1)", -2.0f32),
        ("pow(-3, 9)", -19683.0),
        ("pow(-1.5, 10)", 57.665),
        ("pow(-2, -1)", -0.5),
        ("pow(-2, -2)", 0.25),
        ("pow(-2, 0)", 1.0),
        ("pow(0, 9)", 0.0),
        ("pow(0, -1)", 0.0),
        ("pow(3, -2)", 1.0 / 9.0),
    ] {
        let (base, by) = e[4..e.len() - 1].split_once(", ").unwrap();
        for got in [num(e), at_p(&format!("o = pow(P[0], {by});"), [base.parse().unwrap(), 0.0, 0.0])[0]] {
            assert!((got - want).abs() <= want.abs() * 1e-4, "{e} is {got}, not {want}");
        }
    }
}

#[test]
fn functions_of_one_name_stay_in_their_own_scope() {
    let s = "float h() { return 1; }
        float a() { float h() { return 2; } return h(); }
        float b() { float h() { return 3; } { float h() { return 4; } } return h(); }
        shader s(output color o = 0) { o = color(a(), b(), h()); }";
    let f = Script::read(s).unwrap().flat(&|_| Given::Default).unwrap();
    close(draw(&f, &at([0.0; 3]))[0], [2.0, 3.0, 1.0], "each its own");
    let deep = "float f(float x) {
            float y = x * 10;
            float g(float z) { float k = z + y; float h() { return k + y + x; } return h(); }
            return g(1);
        }
        o = f(P[0]);";
    close(at_p(deep, [2.0, 0.0, 0.0]), [21.0 + 20.0 + 2.0; 3], "all that is around it");
    let gone = "{ float h() { return 4; } } o = h();";
    assert_eq!(why(&format!("shader s(output color o = 0) {{ {gone} }}")).2, "h");
}

#[test]
fn an_index_past_the_end_takes_the_nearest() {
    let body = "float a[3] = {5, 6, 7}; int i = P[0]; o = a[i];";
    for (i, want) in [(-4.0, 5.0), (0.0, 5.0), (1.0, 6.0), (2.0, 7.0), (3.0, 7.0), (90.0, 7.0)] {
        close(at_p(body, [i, 0.0, 0.0]), [want; 3], &format!("item {i}"));
    }
}

#[test]
fn what_is_wanted_reaches_into_a_sum() {
    let p = [0.4, 0.7, 1.9];
    let three = at_p("vector v = noise(P); o = v;", p);
    let sum = at_p("vector v = 2 * noise(P) - 1; o = v;", p);
    close(sum, three.map(|x| 2.0 * x - 1.0), "each of three");
    let one = at_p("float v = 2 * noise(P) - 1; o = v;", p);
    close(one, [2.0 * three[0] - 1.0; 3], "one");
}

#[test]
fn every_parameter_is_known_to_the_ones_behind_it() {
    let s = "struct Pair { float a; float b; };
        shader s(string mode = \"x\", float list[2] = {3, 4}, Pair two = {5, 6},
            float a = (mode == \"x\") + list[1] + two.b, output float o = 0) { o = a; }";
    let s = Script::read(s).unwrap();
    assert_eq!((s.inputs.len(), s.inputs[0].default), (1, Some([11.0; 3])));
}

#[test]
fn a_macro_is_read_as_it_is_where_it_stands() {
    let s = "#define A 1
        shader s(output color o = 0) {
            float a = A, b = 5;
            #define b 9
            #undef A
            float A = 2;
            #define A 7 /* over
                two lines */ + 1
            o = color(a, b, A);
        }";
    let f = Script::read(s).unwrap().flat(&|_| Given::Default).unwrap();
    close(draw(&f, &at([0.0; 3]))[0], [1.0, 9.0, 8.0], "each as it was");
    let many: String = (0..3000).map(|i| format!("#define m{i} {i}\no += m{i};\n")).collect();
    let started = std::time::Instant::now();
    Script::read(&format!("shader s(output color o = 0) {{\n{many}}}")).unwrap();
    assert!(started.elapsed().as_secs() < 5, "took {:?}", started.elapsed());
}

#[test]
fn a_loop_without_a_test_ends_where_the_script_ends_it() {
    let far = "int i = 0; for (;;) { i++; if (i >= 600) break; } o = i;";
    close(at_p(far, [0.0; 3]), [600.0; 3], "past 512");
    let place = "int i = 0; for (;;) { if (i >= 4) break; if (P[0] < i) break; i++; } o = i;";
    close(at_p(place, [1.5, 0.0, 0.0]), [2.0; 3], "by the place");
    let never = "shader s(output float o = 0) { for (;;) { o += 1; if (P[0] > o) break; } }";
    assert_eq!(why(never).1, "endless");
}

#[test]
fn a_script_is_told_how_wide_a_sample_is() {
    let p = [0.25, 2.0, -3.0];
    for (e, want) in [
        ("filterwidth(P[0])", 0.5),
        ("filterwidth(4 * P[1] + 1)", 2.0),
        ("filterwidth(P[0] * P[1])", 0.5 * 2.25),
        ("filterwidth(P[0] - P[1])", 1.0),
        ("filterwidth(floor(P[0]))", 0.0),
        ("filterwidth(3)", 0.0),
        ("filterwidth(u / 5)", 0.1),
        // Half way over the edge at the edge, hard where the value is flat.
        ("aastep(0.25, P[0])", 0.5),
        ("aastep(0.5, P[0])", 0.0),
        ("aastep(0.125, P[0])", 0.75),
        ("aastep(0.5, 0.5)", 1.0),
    ] {
        close(at_p(&format!("o = {e};"), p), [want; 3], e);
    }
    let long = "float x = 0; for (int i = 0; i < 9000; i++) x = x * 0.5 + abs(P[0]); o = filterwidth(x);";
    close(at_p(long, p), [1.0; 3], "a long sum");
    let scaled = "shader s(float size = 1, output float o = 0) { o = filterwidth(3 * P[0] / size); }";
    let f = Script::read(scaled).unwrap().flat(&|_| Given::Wired).unwrap();
    close(draw(&f, &At { wired: vec![(0, [4.0; 3])], ..at(p) })[0], [0.375; 3], "over a wired size");
}

#[test]
fn the_patterns_to_pick_from_read_and_draw() {
    for (name, source) in PATTERNS {
        let s = Script::read(source).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(s.inputs.iter().any(|i| i.kind == Kind::Color) || s.outputs.len() > 3, "{name}");
        assert!(source.starts_with("// ") && source.contains("1 mm"), "{name} says what it is and its unit");
        let f = s.flat(&|_| Given::Default).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut seen = vec![[f32::INFINITY, f32::NEG_INFINITY]; f.outputs.len()];
        for i in 0..400 {
            let t = i as f32;
            for foot in [0.01, 0.3, 40.0] {
                let mut a = at([(t * 7.31) % 90.0 - 45.0, (t * 3.17) % 38.0 - 19.0, (t * 1.39) % 7.0 - 3.5]);
                a.globals[4] = [foot; 3];
                for (o, v) in seen.iter_mut().zip(draw(&f, &a)) {
                    assert!(v.iter().all(|x| x.is_finite() && (0.0..=1.6).contains(x)), "{name} at {i}: {v:?}");
                    *o = [o[0].min(v[1]), o[1].max(v[1])];
                }
            }
        }
        assert!(seen.iter().all(|[lo, hi]| *hi > 1.2 * lo + 0.01), "{name} is flat: {seen:?}");
    }
}
