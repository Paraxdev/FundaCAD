// Hole, loft and sweep operations for the FundaCAD builder, as build123d runs
// them for the Python engine's `hole_feature.py` and the Python engine's `builder.py` `_handle_loft` and
// `_handle_sweep`.
#pragma once
#include "builder_ops.hxx"

#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_TransitionMode.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepFill_CompatibleWires.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeFilling.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BSplCLib.hxx>
#include <ChFi2d_FilletAPI.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomConvert.hxx>
#include <GeomFill_Profiler.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TColStd_Array2OfReal.hxx>
#include <TColgp_Array2OfPnt.hxx>
#include <TopTools_SequenceOfShape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Mat.hxx>

#include <algorithm>
#include <climits>
#include <cmath>

// build123d `Face(Wire.make_polygon(pts, close=True))`, pts flat xyz.
inline BoShape fo_polygon_face(rust::Slice<const double> pts) {
  BO_GUARD(
      BRepBuilderAPI_MakePolygon poly;
      for (size_t i = 0; i + 2 < pts.size(); i += 3) poly.Add(gp_Pnt(pts[i], pts[i + 1], pts[i + 2]));
      poly.Close();
      BRepBuilderAPI_MakeFace mk(poly.Wire(), true);
      if (!mk.IsDone()) throw std::runtime_error("StdFail_NotDone");
      return bo_own(mk.Face());)
}

// build123d `Shape.distance_to(Vector)`, -1 when it cannot be measured.
inline double fo_distance_to_point(const TopoDS_Shape &s, double x, double y, double z) {
  try {
    TopoDS_Vertex v = BRepBuilderAPI_MakeVertex(gp_Pnt(x, y, z));
    BRepExtrema_DistShapeShape d(s, v);
    if (!d.IsDone()) return -1.0;
    return d.Value();
  } catch (...) {
    return -1.0;
  }
}

inline double fo_length(const TopoDS_Shape &s) {
  if (s.IsNull()) return 0.0;
  GProp_GProps p;
  BRepGProp::LinearProperties(s, p);
  return p.Mass();
}

inline void fo_face_wires(const TopoDS_Face &face, TopoDS_Wire &outer, std::vector<TopoDS_Wire> &inner) {
  outer = BRepTools::OuterWire(face);
  for (TopExp_Explorer ex(face, TopAbs_WIRE); ex.More(); ex.Next()) {
    const TopoDS_Wire &w = TopoDS::Wire(ex.Current());
    if (!w.IsSame(outer)) inner.push_back(w);
  }
}

inline bool fo_valid(const TopoDS_Shape &s) {
  try {
    BRepCheck_Analyzer a(s);
    return a.IsValid();
  } catch (...) {
    return false;
  }
}

inline TopoDS_Shape fo_thru_sections(const std::vector<TopoDS_Wire> &wires, bool ruled) {
  if (wires.size() < 2) throw std::runtime_error("ValueError");
  BRepOffsetAPI_ThruSections mk(true, ruled);
  for (const auto &w : wires) mk.AddWire(w);
  mk.Build();
  const TopoDS_Shape &out = mk.Shape();
  // OCCT 7.8 lofts coincident profiles into an empty solid where 7.9, which
  // the Python engine runs, refuses them as not done.
  if (std::abs(bo_volume(out)) < 1e-9) throw std::runtime_error("StdFail_NotDone");
  return out;
}

// build123d `loft(sections)`: every face of every child of `sections` gives
// its outer wire, and a hole lofted the same way is cut out.
inline BoShape fo_loft_impl(const TopoDS_Shape &sections, bool ruled) {
  std::vector<TopoDS_Wire> outers;
  std::vector<std::vector<TopoDS_Wire>> holes;
  for (TopoDS_Iterator it(sections); it.More(); it.Next()) {
    TopTools_IndexedMapOfShape faces;
    TopExp::MapShapes(it.Value(), TopAbs_FACE, faces);
    for (int i = 1; i <= faces.Extent(); ++i) {
      TopoDS_Wire outer;
      std::vector<TopoDS_Wire> inner;
      fo_face_wires(TopoDS::Face(faces.FindKey(i)), outer, inner);
      outers.push_back(outer);
      holes.push_back(inner);
    }
  }
  size_t lo = SIZE_MAX, hi = 0;
  for (const auto &h : holes) {
    lo = std::min(lo, h.size());
    hi = std::max(hi, h.size());
  }
  std::vector<TopoDS_Wire> holeWires;
  if (!holes.empty() && hi > 0) {
    if (lo != hi || hi > 1) throw std::runtime_error("ValueError");
    for (const auto &h : holes) holeWires.push_back(h[0]);
  }
  TopoDS_Shape solid = fo_thru_sections(outers, ruled);
  if (!holeWires.empty()) {
    TopoDS_Shape hollow = fo_thru_sections(holeWires, ruled);
    BoShape tools = bo_compound_new();
    bo_compound_add(*tools, hollow);
    solid = *bo_boolean(solid, *tools, 1, true, 0.0, true);
  }
  if (!fo_valid(solid)) {
    TopoDS_Shell shell;
    BRep_Builder b;
    b.MakeShell(shell);
    for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) b.Add(shell, ex.Current());
    TopoDS_Solid rebuilt;
    b.MakeSolid(rebuilt);
    b.Add(rebuilt, shell);
    solid = bo_unify(rebuilt);
    if (!fo_valid(solid)) throw std::runtime_error("RuntimeError");
  }
  BoShape out = bo_compound_new();
  bo_compound_add(*out, bo_unify(solid));
  return out;
}

inline BoShape fo_loft(const TopoDS_Shape &sections, bool ruled) {
  BO_GUARD(return fo_loft_impl(sections, ruled);)
}

// build123d `sweep(sections=profile, path=path, transition=Transition.RIGHT)`.
inline BoShape fo_sweep_impl(const TopoDS_Shape &profile, const TopoDS_Shape &path) {
  TopoDS_Wire spine;
  if (path.ShapeType() == TopAbs_WIRE) spine = TopoDS::Wire(path);
  else spine = BRepBuilderAPI_MakeWire(TopoDS::Edge(path)).Wire();
  BoShape out = bo_compound_new();
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(profile, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    TopoDS_Wire outer;
    std::vector<TopoDS_Wire> inner;
    fo_face_wires(TopoDS::Face(faces.FindKey(i)), outer, inner);
    std::vector<TopoDS_Wire> all{outer};
    all.insert(all.end(), inner.begin(), inner.end());
    std::vector<TopoDS_Shape> shapes;
    for (const auto &w : all) {
      BRepOffsetAPI_MakePipeShell mk(spine);
      mk.SetMode(false);
      mk.SetTransitionMode(BRepBuilderAPI_RightCorner);
      mk.Add(w, false, false);
      mk.Build();
      mk.MakeSolid();
      shapes.push_back(mk.Shape());
    }
    TopoDS_Shape solid = shapes[0];
    if (shapes.size() > 1) {
      BoShape tools = bo_compound_new();
      for (size_t k = 1; k < shapes.size(); ++k) bo_compound_add(*tools, shapes[k]);
      solid = *bo_boolean(solid, *tools, 1, true, 0.0, true);
    }
    bo_compound_add(*out, bo_unify(solid));
  }
  return out;
}

inline BoShape fo_sweep(const TopoDS_Shape &profile, const TopoDS_Shape &path) {
  BO_GUARD(return fo_sweep_impl(profile, path);)
}

// revolve_feature.py `_screw_revolve`: the profile's extent along the axis, as
// Plane(origin=O, z_dir=D).to_local_coords(profile).bounding_box() measures it.
inline bool fo_axial_extent(const TopoDS_Shape &s, double ox, double oy, double oz, double dx,
                            double dy, double dz, rust::Slice<double> out) {
  try {
    if (s.IsNull() || out.size() < 2) return false;
    gp_Trsf t;
    t.SetTransformation(gp_Ax3(gp_Pnt(ox, oy, oz), gp_Dir(dx, dy, dz)));
    TopoDS_Shape local = BRepBuilderAPI_Transform(s, t).Shape();
    Bnd_Box box;
    BRepBndLib::AddOptimal(local, box, true, false);
    if (box.IsVoid()) return false;
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    out[0] = z0;
    out[1] = z1;
    return true;
  } catch (...) {
    return false;
  }
}

// A compound of the face's outer wire followed by its inner wires.
inline BoShape fo_face_wire_list(const TopoDS_Shape &face) {
  BO_GUARD(
      TopoDS_Wire outer;
      std::vector<TopoDS_Wire> inner;
      fo_face_wires(TopoDS::Face(face), outer, inner);
      BoShape out = bo_compound_new();
      bo_compound_add(*out, outer);
      for (const auto &w : inner) bo_compound_add(*out, w);
      return out;)
}

// `_axial_scale`: scale by `factor` along the unit `d` only, holding the plane at
// axial coordinate `hold`.
inline BoShape fo_axial_scale(const TopoDS_Shape &s, double factor, double dx, double dy,
                              double dz, double hold) {
  auto run = [&]() {
      double d[3] = {dx, dy, dz};
      double k = factor - 1.0;
      gp_Mat m;
      for (int i = 0; i < 3; ++i)
        for (int j = 0; j < 3; ++j) m.SetValue(i + 1, j + 1, 1.0 * (i == j) + k * d[i] * d[j]);
      gp_GTrsf g;
      g.SetVectorialPart(m);
      double off = -k * hold;
      g.SetTranslationPart(gp_XYZ(dx * off, dy * off, dz * off));
      return bo_own(bo_gtransform(s, g));
  };
  BO_GUARD(return run();)
}

// `_screw_revolve`'s sweep of one wire: build123d Edge.make_helix placed on the
// frame (p, x, z), then a pipe shell with its binormal pinned to the axis `d`.
// Throws "ScrewSweepNotDone" when the sweep does not build.
inline BoShape fo_screw_sweep(const TopoDS_Shape &wire, double px, double py, double pz,
                              double xx, double xy, double xz, double zx, double zy, double zz,
                              double dx, double dy, double dz, double radius, double pitch,
                              double height, bool lefthand) {
  auto run = [&]() {
      Handle(Geom_Surface) surf =
          new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), radius);
      gp_Vec dir = gp_Vec((lefthand ? -1.0 : 1.0) * 6.283185307179586, pitch, 0).Normalized();
      double len = (height / dir.Y()) / std::cos(0.0);
      Handle(Geom2d_Line) line = new Geom2d_Line(gp_Pnt2d(0, 0), gp_Dir2d(dir.X(), dir.Y()));
      Handle(Geom2d_TrimmedCurve) curve = new Geom2d_TrimmedCurve(line, 0, len, true, true);
      TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve, surf).Edge();
      BRepLib::BuildCurves3d(edge, 1e-9, GeomAbs_C1, 14, 2000);
      TopoDS_Shape placed =
          edge.Moved(TopLoc_Location(bo_plane_trsf(px, py, pz, xx, xy, xz, zx, zy, zz)));
      TopTools_ListOfShape edges;
      edges.Append(placed);
      BRepBuilderAPI_MakeWire mw;
      mw.Add(edges);
      mw.Build();
      BRepOffsetAPI_MakePipeShell mk(mw.Wire());
      mk.SetMode(gp_Dir(dx, dy, dz));
      mk.Add(wire, false, false);
      mk.Build();
      if (!mk.IsDone()) throw std::runtime_error("ScrewSweepNotDone");
      mk.MakeSolid();
      return bo_own(mk.Shape());
  };
  BO_GUARD(return run();)
}

// The part of an edge between two fractions of its length, travelled as the edge is.
inline BoShape fo_edge_part_impl(const TopoDS_Edge &e, double from, double to) {
  BRepAdaptor_Curve c(e);
  double f, l;
  Handle(Geom_Curve) curve = BRep_Tool::Curve(e, f, l);
  if (curve.IsNull()) throw std::runtime_error("Standard_NullObject");
  bool forward = e.Orientation() == TopAbs_FORWARD;
  double a = forward ? from : 1.0 - to, b = forward ? to : 1.0 - from;
  double length = GCPnts_AbscissaPoint::Length(c);
  GCPnts_AbscissaPoint pa(c, length * a, f), pb(c, length * b, f);
  if (!pa.IsDone() || !pb.IsDone()) throw std::runtime_error("StdFail_NotDone");
  TopoDS_Edge part =
      BRepBuilderAPI_MakeEdge(curve, a <= 0.0 ? f : pa.Parameter(), b >= 1.0 ? l : pb.Parameter()).Edge();
  return bo_own(forward ? part : part.Reversed());
}

inline BoShape fo_edge_part(const TopoDS_Shape &edge, double from, double to) {
  BO_GUARD(return fo_edge_part_impl(TopoDS::Edge(edge), from, to);)
}

// The arc of `radius` that rounds the corner two coplanar edges make at `p`, as [first edge, arc, second edge], each
// edge cut back to the arc.
template <class Fillet>
inline BoShape fo_corner_arc_by(const TopoDS_Edge &first, const TopoDS_Edge &second, const gp_Pnt &p,
                                const gp_Pln &plane, double radius) {
  Fillet mk(first, second, plane);
  if (!mk.Perform(radius) || mk.NbResults(p) < 1) throw std::runtime_error("StdFail_NotDone");
  TopoDS_Edge a, b;
  TopoDS_Edge arc = mk.Result(p, a, b);
  if (arc.IsNull() || a.IsNull() || b.IsNull()) throw std::runtime_error("StdFail_NotDone");
  BoShape out = bo_compound_new();
  bo_compound_add(*out, a);
  bo_compound_add(*out, arc);
  bo_compound_add(*out, b);
  return out;
}

// The analytic fillet of a line and an arc gives up on some corners the general one rounds.
inline BoShape fo_corner_arc_impl(const TopoDS_Edge &first, const TopoDS_Edge &second, const gp_Pnt &p,
                                  const gp_Pln &plane, double radius) {
  try {
    return fo_corner_arc_by<ChFi2d_FilletAPI>(first, second, p, plane, radius);
  } catch (...) {
    return fo_corner_arc_by<ChFi2d_FilletAlgo>(first, second, p, plane, radius);
  }
}

inline BoShape fo_corner_arc(const TopoDS_Shape &first, const TopoDS_Shape &second, double px, double py, double pz,
                             double nx, double ny, double nz, double radius) {
  BO_GUARD(
      gp_Pnt p(px, py, pz);
      return fo_corner_arc_impl(TopoDS::Edge(first), TopoDS::Edge(second), p, gp_Pln(p, gp_Dir(nx, ny, nz)), radius);)
}

// --- curves in space ----------------------------------------------------------

// One smooth edge through the points, flat xyz. A closed one runs back to the first, which is not repeated.
inline BoShape fo_curve_through(rust::Slice<const double> xyz, bool closed) {
  BO_GUARD(
      const int n = (int)(xyz.size() / 3);
      Handle(TColgp_HArray1OfPnt) pts = new TColgp_HArray1OfPnt(1, n);
      for (int i = 0; i < n; ++i) pts->SetValue(i + 1, gp_Pnt(xyz[3 * i], xyz[3 * i + 1], xyz[3 * i + 2]));
      GeomAPI_Interpolate ip(pts, closed, 1e-6);
      ip.Perform();
      if (!ip.IsDone()) throw std::runtime_error("StdFail_NotDone");
      BRepBuilderAPI_MakeEdge mk(ip.Curve());
      return bo_own(mk.Edge());)
}

inline BoShape fo_bezier(rust::Slice<const double> xyz) {
  BO_GUARD(
      const int n = (int)(xyz.size() / 3);
      TColgp_Array1OfPnt poles(1, n);
      for (int i = 0; i < n; ++i) poles.SetValue(i + 1, gp_Pnt(xyz[3 * i], xyz[3 * i + 1], xyz[3 * i + 2]));
      Handle(Geom_BezierCurve) c = new Geom_BezierCurve(poles);
      BRepBuilderAPI_MakeEdge mk(c);
      return bo_own(mk.Edge());)
}

// --- a face over a loop that is not flat ----------------------------------------

// How a surface lies across a curve on it: its normal and how it bends at right angles to the curve.
inline bool fo_lies_across(const Handle(Geom_Surface) &s, const gp_Pnt2d &uv, const gp_Vec &curve, gp_Vec &normal,
                           double &bend) {
  gp_Pnt p;
  gp_Vec du, dv, duu, dvv, duv;
  s->D2(uv.X(), uv.Y(), p, du, dv, duu, dvv, duv);
  normal = du.Crossed(dv);
  const double e = du.Dot(du), f = du.Dot(dv), g = dv.Dot(dv), det = e * g - f * f;
  if (det < 1e-16 || curve.Magnitude() < 1e-12) return false;
  normal.Normalize();
  const gp_Vec across = normal.Crossed(curve.Normalized());
  const double a = (g * across.Dot(du) - f * across.Dot(dv)) / det, b = (e * across.Dot(dv) - f * across.Dot(du)) / det;
  bend = normal.Dot(duu) * a * a + 2.0 * normal.Dot(duv) * a * b + normal.Dot(dvv) * b * b;
  return true;
}

// An edge of the loop and, where the patch has to follow it, the face beside it.
struct FoRim {
  BRepAdaptor_Curve along;
  double lo, hi;
  int order;
  Handle(Geom_Surface) side;
  Handle(Geom2d_Curve) on;
  double turn = 1.0;

  FoRim(const TopoDS_Edge &edge, const TopoDS_Shape &face, int asked)
      : along(edge), lo(along.FirstParameter()), hi(along.LastParameter()), order(asked) {
    if (order == 0) return;
    side = BRep_Tool::Surface(TopoDS::Face(face));
    on = BRep_Tool::CurveOnSurface(edge, TopoDS::Face(face), lo, hi);
    if (on.IsNull()) throw std::runtime_error("StdFail_NotDone");
    for (TopExp_Explorer x(face.Oriented(TopAbs_FORWARD), TopAbs_EDGE); x.More(); x.Next())
      if (x.Current().IsSame(edge)) turn = x.Current().Orientation() == TopAbs_REVERSED ? -1.0 : 1.0;
  }

  double at(double share) const { return lo + (hi - lo) * share; }

  // The way the face runs out over its edge.
  bool leaves(double t, gp_Pnt &p, gp_Vec &out, gp_Vec &normal, double &bend) const {
    gp_Vec d;
    along.D1(t, p, d);
    if (on.IsNull() || !fo_lies_across(side, on->Value(t), d, normal, bend)) return false;
    out = d.Crossed(normal).Normalized() * turn;
    return true;
  }
};

inline std::vector<FoRim> fo_rims(const TopoDS_Shape &loop, const TopoDS_Shape &beside, rust::Slice<const int32_t> order) {
  std::vector<FoRim> out;
  TopoDS_Iterator f(beside);
  for (TopoDS_Iterator e(loop); e.More() && out.size() < order.size(); e.Next(), f.Next())
    out.emplace_back(TopoDS::Edge(e.Value()), f.Value(), order[out.size()]);
  return out;
}

// Which side of an edge `made` lies on: 1 where it goes off along the curve crossed with the normal, -1 on the other.
inline double fo_fill_side(const TopoDS_Face &made, const gp_Pnt &p, const gp_Pnt2d &uv, const gp_Vec &way, double step) {
  ShapeAnalysis_Surface find(BRep_Tool::Surface(made));
  for (double s = step; s > step * 1e-2; s /= 3.0) {
    bool in[2];
    for (int k = 0; k < 2; ++k) {
      const gp_Pnt2d on = find.NextValueOfUV(uv, p.Translated(way * (k == 0 ? s : -s)), 1e-6);
      in[k] = BRepClass_FaceClassifier(made, on, 1e-9).State() == TopAbs_IN;
    }
    if (in[0] != in[1]) return in[0] ? 1.0 : -1.0;
  }
  return 0.0;
}

// Per edge how far `made` stays off it in mm, and off the slope and the bend of the face beside, -1 where nothing was
// asked. A patch that runs back over the face beside it is off by half a turn, not by nothing. Returns the mean of all
// misses, each as a part of what is allowed.
inline double fo_fill_off(const TopoDS_Face &made, const std::vector<FoRim> &rims, double size, double slope_limit,
                          std::vector<double> &off) {
  const Handle(Geom_Surface) got = BRep_Tool::Surface(made);
  ShapeAnalysis_Surface find(got);
  const int steps = 24;
  double sum = 0.0;
  off.clear();
  for (const FoRim &rim : rims) {
    double gap = 0.0, slope = rim.order > 0 ? 0.0 : -1.0, bend = rim.order > 1 ? 0.0 : -1.0;
    double side = 0.0;
    if (rim.order > 0) {
      gp_Pnt p;
      gp_Vec d, normal;
      double bends;
      rim.along.D1(rim.at(0.5), p, d);
      const gp_Pnt2d uv = find.ValueOfUV(p, 1e-6);
      if (fo_lies_across(got, uv, d, normal, bends))
        side = fo_fill_side(made, p, uv, d.Crossed(normal).Normalized(), size * 1e-2);
    }
    for (int k = 0; k <= steps; ++k) {
      const double t = rim.at((double)k / steps);
      gp_Pnt p;
      gp_Vec d, out, here, there;
      double bends, asked;
      rim.along.D1(t, p, d);
      const gp_Pnt2d uv = find.ValueOfUV(p, 1e-6);
      const double away = p.Distance(got->Value(uv.X(), uv.Y()));
      gap = std::max(gap, away);
      sum += away / 1e-2;
      // At a corner two faces ask at once, the edge is judged between them.
      if (rim.order == 0 || k == 0 || k == steps || !fo_lies_across(got, uv, d, here, bends) ||
          !rim.leaves(t, p, out, there, asked))
        continue;
      // Compare the full normals. Projecting across the edge hides tilt along an approximate fit.
      const double angle = here.Angle(there);
      const double turned = side == 0.0 ? std::min(angle, M_PI - angle) : (side == rim.turn ? angle : M_PI - angle);
      if (here.Dot(there) < 0.0) {
        there.Reverse();
        asked = -asked;
      }
      slope = std::max(slope, turned);
      sum += turned / slope_limit;
      if (rim.order > 1) {
        const double miss = std::abs(bends - asked) / std::max(std::abs(asked), 1.0 / size);
        bend = std::max(bend, miss);
        sum += miss / 5e-2;
      }
    }
    off.insert(off.end(), {gap, slope, bend});
  }
  return sum / (rims.size() * (steps + 1));
}

// A point in the middle of the loop, raised by `lift` of its radius the way the faces beside it run out.
inline bool fo_fill_top(const std::vector<FoRim> &rims, double lift, gp_Pnt &top) {
  std::vector<gp_Pnt> around;
  gp_XYZ mid(0.0, 0.0, 0.0);
  gp_Vec up(0.0, 0.0, 0.0);
  for (const FoRim &rim : rims) {
    const double length = GCPnts_AbscissaPoint::Length(rim.along);
    for (int k = 0; k < 8; ++k) {
      gp_Pnt p;
      gp_Vec out, normal;
      double bend;
      if (rim.leaves(rim.at((k + 0.5) / 8), p, out, normal, bend)) up += out * length;
      around.push_back(p);
      mid += p.XYZ();
    }
  }
  if (up.Magnitude() < 1e-9) return false;
  mid /= (double)around.size();
  double radius = 0.0;
  for (const gp_Pnt &p : around) radius += p.Distance(gp_Pnt(mid)) / around.size();
  top = gp_Pnt(mid).Translated(up.Normalized() * (lift * radius));
  return true;
}

// Points up to `reach` past the edges that ask for a bend, where the face would be if it ran on with it.
inline void fo_run_on(BRepOffsetAPI_MakeFilling &mk, const std::vector<FoRim> &rims, double reach, int rows) {
  const int n = std::max(8, 64 / (int)(rims.size() + 1));
  for (const FoRim &rim : rims) {
    for (int k = 0; rim.order > 1 && k < n; ++k) {
      gp_Pnt p;
      gp_Vec out, normal;
      double bend;
      if (!rim.leaves(rim.at((k + 0.5) / n), p, out, normal, bend)) continue;
      for (int r = 1; r <= rows; ++r) {
        const double s = reach * r / rows;
        const bool flat = std::abs(bend) < 1e-9;
        mk.Add(p.Translated(out * (flat ? s : std::sin(bend * s) / bend) +
                            normal * (flat ? 0.0 : (1.0 - std::cos(bend * s)) / bend)));
      }
    }
  }
}

// The face through the edges of `loop`. `order` holds, per edge, 0 to meet it, 1 to leave along and 2 to bend like the
// face `beside` lists at the edge's place. `off` gets what fo_fill_off says of it.
//
// Three weak spots of the kernel shape the tries. It gives up on some loops with one spread of points and takes them
// with the next. It starts from a flat face and cannot leave along a wall that stands upright on that, so some tries
// start from a raised one. Its own bend constraint ends up flat across the edge, so points past the edge stand in.
inline BoShape fo_fill_loop_impl(const TopoDS_Shape &loop, const TopoDS_Shape &beside, rust::Slice<const int32_t> order,
                                 double slope_limit, rust::Slice<double> off) {
  struct Try {
    int points, rounds;
    double lift, reach;
    int rows;
  };
  const std::vector<FoRim> rims = fo_rims(loop, beside, order);
  const bool bends = std::any_of(rims.begin(), rims.end(), [](const FoRim &r) { return r.order > 1; });
  const bool tangent = !bends && std::any_of(rims.begin(), rims.end(), [](const FoRim &r) { return r.order == 1; });
  // Start tangent fits with the densest constraints, then raise the center for steep or flared walls.
  const Try slopes[] = {{30, 2, 0.0, 0, 0}, {20, 2, 0.75, 0, 0}, {20, 3, 0.6, 0, 0}, {15, 2, 0.6, 0, 0},
                        {20, 3, 0.3, 0, 0}, {20, 3, 1.0, 0, 0}, {20, 3, 0.0, 0, 0}, {15, 2, 0.0, 0, 0},
                        {10, 1, 0.0, 0, 0}};
  const Try tries[] = {{20, 3, 0.0, 0.08, 2}, {15, 2, 0.0, 0.04, 3}, {30, 2, 0.0, 0.08, 2}, {10, 1, 0.0, 0.04, 3},
                       {20, 3, 0.6, 0.08, 2}, {15, 2, 0.6, 0.04, 3}, {15, 2, 0.75, 0.04, 3}, {20, 3, 0.3, 0.08, 2},
                       {20, 3, 1.0, 0.08, 2}};
  Bnd_Box box;
  BRepBndLib::Add(loop, box);
  const double size = std::sqrt(box.SquareExtent());
  TopoDS_Shape best;
  double least = 0.0;
  std::string failed = "StdFail_NotDone";
  std::vector<double> found;
  for (const Try &t : (tangent ? slopes : tries)) {
    fc_range();
    try {
      BRepOffsetAPI_MakeFilling mk(bends ? 4 : 3, t.points, t.rounds, false, 1e-5, 1e-4, tangent ? slope_limit : 1e-2,
                                   0.1, 8, t.lift > 0.0 ? 30 : 15);
      if (t.lift > 0.0) {
        gp_Pnt top;
        if (!fo_fill_top(rims, t.lift, top)) continue;
        BRepOffsetAPI_MakeFilling raised(3, 15, 2);
        for (TopoDS_Iterator e(loop); e.More(); e.Next()) raised.Add(TopoDS::Edge(e.Value()), GeomAbs_C0);
        raised.Add(top);
        raised.Build();
        if (!raised.IsDone() || raised.Shape().ShapeType() != TopAbs_FACE) continue;
        mk.LoadInitSurface(TopoDS::Face(raised.Shape()));
      }
      size_t i = 0;
      TopoDS_Iterator f(beside);
      for (TopoDS_Iterator e(loop); e.More() && i < order.size(); e.Next(), f.Next(), ++i) {
        if (order[i] == 0) mk.Add(TopoDS::Edge(e.Value()), GeomAbs_C0);
        else mk.Add(TopoDS::Edge(e.Value()), TopoDS::Face(f.Value()), GeomAbs_G1);
      }
      fo_run_on(mk, rims, t.reach * size, t.rows);
      mk.Build();
      if (!mk.IsDone()) continue;
      const TopoDS_Shape made = mk.Shape();
      if (made.IsNull() || made.ShapeType() != TopAbs_FACE || !fo_valid(made)) continue;
      double mean = fo_fill_off(TopoDS::Face(made), rims, size, slope_limit, found), gap = 0.0, worst = 0.0;
      for (size_t k = 0; k < found.size(); k += 3) {
        gap = std::max(gap, found[k]);
        worst = std::max({worst, found[k] / 1e-2, found[k + 1] / slope_limit, found[k + 2] / 5e-2});
      }
      if (gap > 2e-2) mean += 1e6 * gap;
      // A raise the edges did not ask for is only worth it when it brings the surface much nearer.
      if (worst < 1.0 || best.IsNull() || mean < (t.lift > 0.0 ? 0.5 : 1.0) * least) {
        best = made;
        least = mean;
        std::copy(found.begin(), found.end(), off.begin());
      }
      if (worst < 1.0) break;
    } catch (Standard_Failure &e) {
      failed = e.DynamicType()->Name();
    }
  }
  if (best.IsNull()) throw std::runtime_error(failed);
  return bo_own(best);
}

inline BoShape fo_fill_loop(const TopoDS_Shape &loop, const TopoDS_Shape &beside, rust::Slice<const int32_t> order,
                            double slope_limit, rust::Slice<double> off) {
  BO_GUARD(return fo_fill_loop_impl(loop, beside, order, slope_limit, off);)
}

// --- skins through rows of one outline ---------------------------------------

using FoRow = std::vector<double>;  // x*w, y*w, z*w, w of each pole

// What a skin does at its first or last row: `order` 1 leaves with the slope `q`, 2 with no bend.
struct FoEnd {
  int order;
  FoRow q;
};

struct FoBasis {
  int degree;
  std::vector<double> knots;
  std::vector<int> mults;
};

// An edge as a B-spline that runs the way its wire does.
inline Handle(Geom_BSplineCurve) fo_edge_spline(const TopoDS_Edge &e) {
  double f, l;
  Handle(Geom_Curve) c = BRep_Tool::Curve(e, f, l);
  if (c.IsNull()) throw std::runtime_error("Standard_NullObject");
  Handle(Geom_TrimmedCurve) part = new Geom_TrimmedCurve(c, f, l);
  Handle(Geom_BSplineCurve) out = GeomConvert::CurveToBSplineCurve(part, Convert_RationalC1);
  if (out->IsPeriodic()) out->SetNotPeriodic();
  if (e.Orientation() == TopAbs_REVERSED) out->Reverse();
  return out;
}

inline FoBasis fo_basis(const Handle(Geom_BSplineCurve) & c) {
  FoBasis b;
  b.degree = c->Degree();
  for (int i = 1; i <= c->NbKnots(); ++i) {
    b.knots.push_back(c->Knot(i));
    b.mults.push_back(c->Multiplicity(i));
  }
  return b;
}

// The surface through `rows` at the heights `at`, cubic between them.
inline Handle(Geom_BSplineSurface) fo_skin(const FoBasis &u, const std::vector<FoRow> &rows, const std::vector<double> &at,
                                           const FoEnd &first, const FoEnd &last) {
  const int n = (int)rows.size(), m = n + 2, dim = (int)rows[0].size();
  TColStd_Array1OfReal flat(1, m + 4), params(1, m);
  TColStd_Array1OfInteger order(1, m);
  std::vector<double> q;
  auto put = [&](int i, double t, int o, const FoRow &r) {
    params(i) = t;
    order(i) = o;
    q.insert(q.end(), r.begin(), r.end());
  };
  put(1, at[0], 0, rows[0]);
  put(2, at[0], first.order, first.q);
  for (int i = 1; i + 1 < n; ++i) put(i + 2, at[i], 0, rows[i]);
  put(m - 1, at[n - 1], last.order, last.q);
  put(m, at[n - 1], 0, rows[n - 1]);
  for (int i = 1; i <= 4; ++i) {
    flat(i) = at[0];
    flat(m + i) = at[n - 1];
  }
  for (int i = 1; i + 1 < n; ++i) flat(4 + i) = at[i];
  int failed = 0;
  BSplCLib::Interpolate(3, flat, params, order, dim, q[0], failed);
  if (failed != 0) throw std::runtime_error("StdFail_NotDone");

  const int nu = dim / 4;
  TColgp_Array2OfPnt poles(1, nu, 1, m);
  TColStd_Array2OfReal weights(1, nu, 1, m);
  for (int j = 0; j < m; ++j) {
    for (int i = 0; i < nu; ++i) {
      const double *a = &q[(size_t)j * dim + 4 * i];
      if (!(a[3] > 1e-9)) throw std::runtime_error("StdFail_NotDone");
      poles(i + 1, j + 1) = gp_Pnt(a[0] / a[3], a[1] / a[3], a[2] / a[3]);
      weights(i + 1, j + 1) = a[3];
    }
  }
  TColStd_Array1OfReal uk(1, (int)u.knots.size()), vk(1, n);
  TColStd_Array1OfInteger um(1, (int)u.knots.size()), vm(1, n);
  for (int i = 1; i <= uk.Length(); ++i) {
    uk(i) = u.knots[i - 1];
    um(i) = u.mults[i - 1];
  }
  for (int i = 1; i <= n; ++i) {
    vk(i) = at[i - 1];
    vm(i) = i == 1 || i == n ? 4 : 1;
  }
  return new Geom_BSplineSurface(poles, weights, uk, vk, um, vm, u.degree, 3);
}

// The whole of `s` as a face, a flat one on a plane.
inline TopoDS_Face fo_skin_face(const Handle(Geom_BSplineSurface) & s) {
  GeomLib_IsPlanarSurface plane(s, 1e-7);
  if (plane.IsPlanar()) {
    double u0, u1, v0, v1;
    s->Bounds(u0, u1, v0, v1);
    BRepBuilderAPI_MakeWire ring;
    ring.Add(BRepBuilderAPI_MakeEdge(s->VIso(v0)));
    ring.Add(BRepBuilderAPI_MakeEdge(s->UIso(u1)));
    ring.Add(BRepBuilderAPI_MakeEdge(s->VIso(v1)));
    ring.Add(BRepBuilderAPI_MakeEdge(s->UIso(u0)));
    if (ring.IsDone()) {
      BRepBuilderAPI_MakeFace face(plane.Plan(), ring.Wire(), true);
      if (face.IsDone()) return face.Face();
    }
  }
  BRepBuilderAPI_MakeFace face(s, 1e-7);
  if (!face.IsDone()) throw std::runtime_error("StdFail_NotDone");
  return face.Face();
}

// The one closed solid `faces` bound.
inline TopoDS_Shape fo_solid_of(const std::vector<TopoDS_Face> &faces) {
  BRepBuilderAPI_Sewing sew(1e-5);
  for (const TopoDS_Face &f : faces) sew.Add(f);
  sew.Perform();
  TopTools_IndexedMapOfShape shells;
  TopExp::MapShapes(sew.SewedShape(), TopAbs_SHELL, shells);
  if (shells.Extent() != 1 || sew.NbFreeEdges() > 0) throw std::runtime_error("StdFail_NotDone");
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shells(1))).Solid();
  BRepLib::OrientClosedSolid(solid);
  if (!fo_valid(solid) || bo_volume(solid) < 1e-9) throw std::runtime_error("StdFail_NotDone");
  return solid;
}

// The slope of the parabola or cubic through the rows nearest one end.
inline FoRow fo_end_slope(const std::vector<FoRow> &rows, const std::vector<double> &at, bool last) {
  const int n = (int)rows.size(), k = std::min(n, 5);
  auto pick = [&](int i) { return last ? n - 1 - i : i; };
  FoRow out(rows[0].size(), 0.0);
  const double t0 = at[pick(0)];
  for (int i = 0; i < k; ++i) {
    double c = 0.0;
    if (i == 0) {
      for (int j = 1; j < k; ++j) c += 1.0 / (t0 - at[pick(j)]);
    } else {
      c = 1.0 / (at[pick(i)] - t0);
      for (int j = 1; j < k; ++j) {
        if (j != i) c *= (t0 - at[pick(j)]) / (at[pick(i)] - at[pick(j)]);
      }
    }
    for (size_t d = 0; d < out.size(); ++d) out[d] += c * rows[pick(i)][d];
  }
  return out;
}

// Each face of `profile` carried through the places `rows` (12 numbers each, a similarity by rows) at the heights
// `at`. A leg ends at every row in `joints`, and the skin may turn off sharply there.
inline BoShape fo_sweep_rows_impl(const TopoDS_Shape &profile, rust::Slice<const double> rows,
                                  rust::Slice<const double> at, rust::Slice<const size_t> joints) {
  std::vector<gp_Trsf> place;
  for (size_t i = 0; i + 11 < rows.size(); i += 12) {
    const double *m = &rows[i];
    gp_Trsf t;
    t.SetValues(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
    place.push_back(t);
  }
  BoShape out = bo_compound_new();
  for (TopExp_Explorer f(profile, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face &section = TopoDS::Face(f.Current());
    std::vector<TopoDS_Face> faces{TopoDS::Face(BRepBuilderAPI_Transform(section, place.front(), true).Shape()),
                                   TopoDS::Face(BRepBuilderAPI_Transform(section, place.back(), true).Shape())};
    for (TopExp_Explorer e(section, TopAbs_EDGE); e.More(); e.Next()) {
      Handle(Geom_BSplineCurve) c = fo_edge_spline(TopoDS::Edge(e.Current()));
      const FoBasis basis = fo_basis(c);
      for (size_t leg = 0; leg + 1 < joints.size(); ++leg) {
        std::vector<FoRow> skin;
        std::vector<double> heights;
        for (size_t r = joints[leg]; r <= joints[leg + 1]; ++r) {
          FoRow row;
          for (int i = 1; i <= c->NbPoles(); ++i) {
            const gp_Pnt p = c->Pole(i).Transformed(place[r]);
            const double w = c->Weight(i);
            row.insert(row.end(), {p.X() * w, p.Y() * w, p.Z() * w, w});
          }
          skin.push_back(row);
          heights.push_back(at[r]);
        }
        faces.push_back(fo_skin_face(fo_skin(basis, skin, heights, {1, fo_end_slope(skin, heights, false)},
                                             {1, fo_end_slope(skin, heights, true)})));
      }
    }
    bo_compound_add(*out, fo_solid_of(faces));
  }
  return out;
}

inline BoShape fo_sweep_rows(const TopoDS_Shape &profile, rust::Slice<const double> rows, rust::Slice<const double> at,
                             rust::Slice<const size_t> joints) {
  BO_GUARD(return fo_sweep_rows_impl(profile, rows, at, joints);)
}

struct FoSection {
  gp_Pnt centre;
  gp_Vec normal;
  std::vector<TopoDS_Wire> rings;  // the outline, then its hole
};

inline FoSection fo_section(const TopoDS_Face &f) {
  FoSection s;
  TopoDS_Wire outer;
  fo_face_wires(f, outer, s.rings);
  s.rings.insert(s.rings.begin(), outer);
  BRepAdaptor_Surface plane(f);
  if (plane.GetType() != GeomAbs_Plane) throw std::runtime_error("ValueError");
  s.normal = gp_Vec(plane.Plane().Axis().Direction());
  GProp_GProps mass;
  BRepGProp::SurfaceProperties(f, mass);
  s.centre = mass.CentreOfMass();
  return s;
}

// The side of the way round `edges` that their area lies on, 1 for `n` x the tangent.
inline double fo_inner_side(const std::vector<Handle(Geom_BSplineCurve)> &edges, const gp_Vec &n) {
  gp_Vec area(0, 0, 0);
  const gp_Pnt o = edges[0]->StartPoint();
  for (const auto &c : edges) {
    const int k = 32;
    const double a = c->FirstParameter(), b = c->LastParameter();
    for (int i = 0; i < k; ++i) {
      area += gp_Vec(o, c->Value(a + (b - a) * i / k)).Crossed(gp_Vec(o, c->Value(a + (b - a) * (i + 1) / k)));
    }
  }
  return area.Dot(n) < 0.0 ? -1.0 : 1.0;
}

inline gp_Vec fo_tangent(const Handle(Geom_BSplineCurve) & c, double u) {
  gp_Pnt p;
  gp_Vec d;
  c->D1(u, p, d);
  if (d.Magnitude() < 1e-12) throw std::runtime_error("StdFail_NotDone");
  return d.Normalized();
}

// Where the poles of edge `k` go as its outline shrinks into its own plane, by one everywhere.
inline FoRow fo_shrink_row(const std::vector<Handle(Geom_BSplineCurve)> &edges, size_t k, const gp_Vec &n, double side) {
  const Handle(Geom_BSplineCurve) &c = edges[k];
  auto inward = [&](const gp_Vec &t) { return n.Crossed(t) * side; };
  auto corner = [&](const Handle(Geom_BSplineCurve) & into, const Handle(Geom_BSplineCurve) & out, const gp_Vec &t) {
    const gp_Vec a = inward(fo_tangent(into, into->LastParameter())), b = inward(fo_tangent(out, out->FirstParameter()));
    const double open = 1.0 + a.Dot(b);
    if (open < 0.02) throw std::runtime_error("StdFail_NotDone");
    return ((a + b) / open).Dot(t);
  };
  const size_t count = edges.size();
  const double u0 = c->FirstParameter(), u1 = c->LastParameter();
  const double from = corner(edges[(k + count - 1) % count], c, fo_tangent(c, u0));
  const double to = corner(c, edges[(k + 1) % count], fo_tangent(c, u1));
  const int degree = c->Degree(), m = c->NbPoles();
  const TColStd_Array1OfReal &flat = c->KnotSequence();
  TColStd_Array1OfReal at(1, m);
  TColStd_Array1OfInteger order(1, m);
  std::vector<double> q;
  TColStd_Array1OfReal weights(1, m);
  c->Weights(weights);
  for (int i = 1; i <= m; ++i) {
    double u = 0.0;
    for (int j = 1; j <= degree; ++j) u += flat(flat.Lower() - 1 + i + j) / degree;
    u = std::min(std::max(u, u0), u1);
    at(i) = u;
    order(i) = 0;
    double w = 0.0;
    BSplCLib::D0(u, 0, degree, false, weights, BSplCLib::NoWeights(), c->Knots(), &c->Multiplicities(), w);
    const gp_Vec t = fo_tangent(c, u);
    const double share = (u - u0) / (u1 - u0);
    const gp_Vec d = (inward(t) + t * (from + (to - from) * share)) * w;
    q.insert(q.end(), {d.X(), d.Y(), d.Z()});
  }
  int failed = 0;
  BSplCLib::Interpolate(degree, flat, at, order, 3, q[0], failed);
  if (failed != 0) throw std::runtime_error("StdFail_NotDone");
  FoRow out;
  for (int i = 0; i < m; ++i) out.insert(out.end(), {q[3 * i], q[3 * i + 1], q[3 * i + 2], 0.0});
  return out;
}

// Whether a skin turns back on itself, or past one of the planes in `held`.
inline bool fo_skin_folds(const Handle(Geom_BSplineSurface) & s, const std::vector<double> &at,
                          const std::vector<std::pair<gp_Pnt, gp_Vec>> &held) {
  double u0, u1, v0, v1;
  s->Bounds(u0, u1, v0, v1);
  const int across = 12, up = 16;
  for (int i = 0; i <= across; ++i) {
    const double u = u0 + (u1 - u0) * i / across;
    gp_Vec before;
    for (size_t row = 0; row + 1 < at.size(); ++row) {
      for (int k = row == 0 ? 0 : 1; k <= up; ++k) {
        const double v = at[row] + (at[row + 1] - at[row]) * k / up;
        gp_Pnt p;
        gp_Vec du, dv;
        s->D1(u, v, p, du, dv);
        if (before.Magnitude() > 0.0 && du.Dot(before) <= 0.0) return true;
        before = du;
        for (const auto &h : held) {
          if (gp_Vec(h.first, p).Dot(h.second) < -1e-6) return true;
        }
      }
    }
  }
  return false;
}

// A smooth skin through the flat faces of `sections`. `how` holds what each end does, 0 free, 1 straight out of its
// profile, 2 in the profile's plane, and how strongly as a share of the way between the profiles.
inline BoShape fo_loft_ends_impl(const TopoDS_Shape &sections, rust::Slice<const double> how, bool &folds) {
  std::vector<FoSection> all;
  for (TopExp_Explorer f(sections, TopAbs_FACE); f.More(); f.Next()) all.push_back(fo_section(TopoDS::Face(f.Current())));
  const size_t n = all.size(), last = n - 1;
  if (n < 2 || how.size() < 4) throw std::runtime_error("ValueError");
  const size_t rings = all[0].rings.size();
  std::vector<double> at{0.0};
  for (size_t i = 0; i < n; ++i) {
    if (all[i].rings.size() != rings || rings > 2) throw std::runtime_error("ValueError");
    if (i == 0) continue;
    const double step = all[i].centre.Distance(all[i - 1].centre);
    if (step < 1e-6) throw std::runtime_error("ValueError");
    at.push_back(at.back() + step);
  }
  // The normals of the two ends, along the way the skin runs.
  const gp_Vec into(all[0].centre, all[1].centre), out(all[last - 1].centre, all[last].centre);
  const gp_Vec ends[2] = {all[0].normal * (all[0].normal.Dot(into) < 0.0 ? -1.0 : 1.0),
                          all[last].normal * (all[last].normal.Dot(out) < 0.0 ? -1.0 : 1.0)};
  std::vector<std::pair<gp_Pnt, gp_Vec>> held;
  if (how[0] != 0.0 || n == 2) held.push_back({all[0].centre, ends[0]});
  if (how[2] != 0.0 || n == 2) held.push_back({all[last].centre, ends[1].Reversed()});

  std::vector<TopoDS_Face> faces;
  std::vector<TopoDS_Wire> caps[2];
  double sides[2] = {1.0, 1.0};
  for (size_t ring = 0; ring < rings; ++ring) {
    TopTools_SequenceOfShape wires;
    for (const auto &s : all) wires.Append(s.rings[ring]);
    BRepFill_CompatibleWires alike(wires);
    alike.SetPercent(0.1);
    alike.Perform(true);
    if (!alike.IsDone()) throw std::runtime_error("StdFail_NotDone");
    std::vector<std::vector<Handle(Geom_BSplineCurve)>> edges(n);
    for (size_t i = 0; i < n; ++i) {
      const TopoDS_Wire w = TopoDS::Wire(alike.Shape().Value((int)i + 1));
      for (BRepTools_WireExplorer e(w); e.More(); e.Next()) edges[i].push_back(fo_edge_spline(e.Current()));
      if (edges[i].empty() || edges[i].size() != edges[0].size()) throw std::runtime_error("StdFail_NotDone");
      if (i == 0) caps[0].push_back(w);
      if (i == last) caps[1].push_back(w);
    }
    const size_t count = edges[0].size();
    // Rows of poles that belong together, over one basis for each edge.
    for (size_t k = 0; k < count; ++k) {
      GeomFill_Profiler common;
      for (size_t i = 0; i < n; ++i) common.AddCurve(edges[i][k]);
      common.Perform(1e-7);
      TColStd_Array1OfReal knots(1, common.NbKnots());
      TColStd_Array1OfInteger mults(1, common.NbKnots());
      common.KnotsAndMults(knots, mults);
      for (size_t i = 0; i < n; ++i) {
        TColgp_Array1OfPnt poles(1, common.NbPoles());
        TColStd_Array1OfReal weights(1, common.NbPoles());
        common.Poles((int)i + 1, poles);
        common.Weights((int)i + 1, weights);
        const double unit = weights(1);
        for (int j = 1; j <= weights.Length(); ++j) weights(j) /= unit;
        if (std::abs(weights(weights.Length()) - 1.0) > 1e-9) throw std::runtime_error("StdFail_NotDone");
        edges[i][k] = new Geom_BSplineCurve(poles, weights, knots, mults, common.Degree());
      }
    }
    const double way[2] = {fo_inner_side(edges[0], ends[0]), fo_inner_side(edges[last], ends[1])};
    if (ring == 0) {
      sides[0] = way[0];
      sides[1] = way[1];
    }
    for (size_t k = 0; k < count; ++k) {
      std::vector<FoRow> rows;
      for (size_t i = 0; i < n; ++i) {
        FoRow row;
        for (int j = 1; j <= edges[i][k]->NbPoles(); ++j) {
          const gp_Pnt p = edges[i][k]->Pole(j);
          const double w = edges[i][k]->Weight(j);
          row.insert(row.end(), {p.X() * w, p.Y() * w, p.Z() * w, w});
        }
        rows.push_back(row);
      }
      FoEnd set[2];
      for (int end = 0; end < 2; ++end) {
        const double mode = how[2 * end], strength = how[2 * end + 1];
        const auto &own = edges[end == 0 ? 0 : last];
        set[end] = {mode == 0.0 ? 2 : 1, FoRow(rows[0].size(), 0.0)};
        if (mode == 1.0) {
          const gp_Vec d = ends[end] * strength;
          for (int j = 0; j < own[k]->NbPoles(); ++j) {
            const double w = own[k]->Weight(j + 1);
            set[end].q[4 * j] = d.X() * w;
            set[end].q[4 * j + 1] = d.Y() * w;
            set[end].q[4 * j + 2] = d.Z() * w;
          }
        } else if (mode == 2.0) {
          // Material lies inside the outline and outside the hole, and the skin leaves over it.
          set[end].q = fo_shrink_row(own, k, ends[end], ring == 0 ? way[end] : -way[end]);
          for (double &x : set[end].q) x *= end == 0 ? strength : -strength;
        }
      }
      Handle(Geom_BSplineSurface) skin = fo_skin(fo_basis(edges[0][k]), rows, at, set[0], set[1]);
      if (fo_skin_folds(skin, at, held)) {
        folds = true;
        throw std::runtime_error("StdFail_NotDone");
      }
      faces.push_back(fo_skin_face(skin));
    }
    if (ring == 1) {
      for (int end = 0; end < 2; ++end) {
        if (way[end] == sides[end]) caps[end][1] = TopoDS::Wire(caps[end][1].Reversed());
      }
    }
  }
  for (int end = 0; end < 2; ++end) {
    const FoSection &s = all[end == 0 ? 0 : last];
    BRepBuilderAPI_MakeFace cap(gp_Pln(s.centre, gp_Dir(ends[end] * sides[end])), caps[end][0], false);
    if (rings == 2) cap.Add(caps[end][1]);
    if (!cap.IsDone()) throw std::runtime_error("StdFail_NotDone");
    faces.push_back(cap.Face());
  }
  BoShape made = bo_compound_new();
  bo_compound_add(*made, fo_solid_of(faces));
  return made;
}

inline BoShape fo_loft_ends(const TopoDS_Shape &sections, rust::Slice<const double> how, bool &folds) {
  folds = false;
  BO_GUARD(return fo_loft_ends_impl(sections, how, folds);)
}
