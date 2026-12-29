use super::*;

type X = [f32; 3];

/// Where a script is drawn: P, N, I and Uv, then what its wired inputs hold.
#[derive(Clone, Default)]
struct At {
    globals: [X; 4],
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
    At { globals: [p, [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [p[0], p[1], 0.0]], wired: vec![] }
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
fn a_script_can_be_read_on_another_thread() {
    fn sent<T: Send + Sync + 'static>() {}
    sent::<Script>();
    sent::<Flat>();
}
