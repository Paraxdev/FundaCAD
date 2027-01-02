// the Python engine's `section_blend.py`: fillets and chamfers built from their cross section
// for the ones BRepFilletAPI refuses. At each sample along the edge the two
// faces give the ball centre, its contacts and the arc (a G2 curve, a conic or
// a chord), the section closes a hair outside the body, the sections are lofted
// and the loft is cut from a convex edge or fused onto a concave one.
#pragma once
#include "rust/cxx.h"
#include <bindings_common.hxx>
#include "blend_ops.hxx"

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Curve2d.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <ElSLib.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_FindPlane.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_ShapeProximity.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GC_MakeSegment.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BezierSurface.hxx>
#include <ShapeFix_Solid.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TColStd_Array1OfReal.hxx>
#include <TColStd_Array2OfReal.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TColgp_Array2OfPnt.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_DataMapOfShapeShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Lin.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <chrono>
#include <exception>
#include <cmath>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <tuple>
#include <vector>

#include "edge_curvature.hxx"

namespace secblend {

const double G2_SETBACK = 1.55;
const double G2_TENSION = 0.5;
// The degree 7 G3 section's setback, about 1.4588: its midpoint sits as far
// from the corner as the G2 section's, 3/8 of 1.55 against 51/128 of this.
const double G3_SETBACK = G2_SETBACK * 3.0 / 8.0 * 128.0 / 51.0;
const int SKIN_STEPS = 4;
// Faces whose normals are closer than this, in degrees, are taken as tangent: a round between them has no size left.
const double FADE_DEG = 0.5;

struct SectionError {
  std::string msg;
};
struct DraftGaveUp : SectionError {
  explicit DraftGaveUp(const std::string &m) { msg = m; }
};

enum class Misfit { None, IntoBody = 3, Mixed, Split, Overlap, Curve, Off };

const double FITS_NONE = -1.0, FITS_UNKNOWN = -2.0;

// The largest fuzzy value, in mm, of the coarse retry of a boolean that would not combine.
const double COARSE_FUZZ_MAX = 0.1;

// The blend does not fit the edge at the asked size. `fits` is the largest
// share of that size that does, FITS_NONE when none does and FITS_UNKNOWN when
// the search ran out of time.
struct TooLarge : SectionError {
  Misfit why;
  double fits;
  gp_Pnt at;
  TooLarge(Misfit w, double f, const gp_Pnt &p) : why(w), fits(f), at(p) { msg = "the blend does not fit the edge"; }
};

// An inside corner the section build cannot mitre at any size, so no fit search runs for it.
struct Unmitred : TooLarge {
  explicit Unmitred(const gp_Pnt &p) : TooLarge(Misfit::Overlap, FITS_UNKNOWN, p) {}
};

// Opt needs C++17, which the bridges do not build with.
template <typename T> struct Opt {
  bool has = false;
  T val{};
  Opt() {}
  Opt(const T &v) : has(true), val(v) {}
  explicit operator bool() const { return has; }
  T &operator*() { return val; }
  const T &operator*() const { return val; }
  T *operator->() { return &val; }
  const T *operator->() const { return &val; }
  void reset() { has = false; }
};

inline SectionError err(const std::string &m) { return SectionError{m}; }

// The job was cancelled. Not a SectionError, so no fallback swallows it.
struct Cancelled {};

// The cancel of the job this thread is building for, while blend_section runs.
// Every boolean takes a fresh range from it, so OCCT can stop mid boolean too.
struct CancelScope {
  Message_ProgressScope scope;
  CancelScope *prev;
  explicit CancelScope(const Message_ProgressRange &range);
  ~CancelScope();
  CancelScope(const CancelScope &) = delete;
  CancelScope &operator=(const CancelScope &) = delete;
};

inline CancelScope *&current_cancel() {
  static thread_local CancelScope *cur = nullptr;
  return cur;
}

inline CancelScope::CancelScope(const Message_ProgressRange &range)
    : scope(range, nullptr, 1.0, true), prev(current_cancel()) {
  current_cancel() = this;
}

inline CancelScope::~CancelScope() { current_cancel() = prev; }

inline void check_cancel() {
  CancelScope *c = current_cancel();
  if (c != nullptr && c->scope.UserBreak()) throw Cancelled{};
}

inline Message_ProgressRange next_range() {
  CancelScope *c = current_cancel();
  return c != nullptr ? c->scope.Next() : Message_ProgressRange();
}

inline gp_Vec V(const gp_Pnt &p) { return gp_Vec(p.X(), p.Y(), p.Z()); }
inline gp_Pnt P(const gp_Vec &v) { return gp_Pnt(v.X(), v.Y(), v.Z()); }

inline double conic_weight_scale(double profile) {
  double p = std::isnan(profile) ? 0.0 : std::max(-0.99, std::min(0.95, profile));
  return p <= 0 ? 1.0 + p : 1.0 / (1.0 - p);
}

// A G2 section with every weight 1. The profile used to scale the middle
// weight, up to 20, and 400 at a corner patch, which kept OCCT's booleans busy
// for minutes. Here it slides the control points instead: towards the corner
// for a fuller section, towards the chord for a flatter one. The first three
// points stay on each face's tangent line, so the curvature still meets the
// face at zero, and profile 0 is exactly the plain G2 section.
inline std::vector<gp_Vec> g2_poles(const gp_Vec &Qa, const gp_Vec &K, const gp_Vec &Qb, double profile) {
  double p = std::isnan(profile) ? 0.0 : std::max(-0.99, std::min(0.95, profile));
  double t = 1 - G2_TENSION;
  std::vector<gp_Vec> ps = {Qa, Qa + (K - Qa).Multiplied(t), K, Qb + (K - Qb).Multiplied(t), Qb};
  for (int n = 4; n < 6; ++n) {
    std::vector<gp_Vec> up = {ps.front()};
    for (int i = 1; i <= n; ++i) {
      double a = static_cast<double>(i) / (n + 1);
      up.push_back(ps[i - 1].Multiplied(a) + ps[i].Multiplied(1 - a));
    }
    up.push_back(ps.back());
    ps = up;
  }
  if (std::abs(p) < 1e-12) return ps;
  gp_Vec M = (Qa + Qb).Multiplied(0.5);
  std::vector<gp_Vec> limit = p > 0 ? std::vector<gp_Vec>{Qa, K, K, K, K, K, Qb}
                                    : std::vector<gp_Vec>{Qa, Qa, Qa, M, Qb, Qb, Qb};
  double w = std::abs(p);
  for (size_t i = 1; i + 1 < ps.size(); ++i) ps[i] = ps[i].Multiplied(1 - w) + limit[i].Multiplied(w);
  return ps;
}

// `cont` is the continuity with the faces, 1, 2 or 3: how far each contact sits from the edge, in radii.
inline double setback_of(int cont) { return cont >= 3 ? G3_SETBACK : cont == 2 ? G2_SETBACK : 1.0; }

// A G3 section: degree 7, weights 1, four poles evenly spaced on each face's
// tangent line, so curvature and its rate both meet the face at zero. The
// profile slides the inner three of each four along their line, towards the
// corner or back to the contact, so every one stays on it.
inline std::vector<gp_Vec> g3_poles(const gp_Vec &Qa, const gp_Vec &K, const gp_Vec &Qb, double profile) {
  double p = std::isnan(profile) ? 0.0 : std::max(-0.99, std::min(0.95, profile));
  double w = std::abs(p);
  std::vector<gp_Vec> ps(8);
  for (int i = 0; i < 4; ++i) {
    double f = i / 4.0;
    if (i > 0) f = p > 0 ? f * (1 - w) + w : f * (1 - w);
    ps[i] = Qa + (K - Qa).Multiplied(f);
    ps[7 - i] = Qb + (K - Qb).Multiplied(f);
  }
  return ps;
}

enum class Op { Cut, Fuse, Common };

inline int solid_count(const TopoDS_Shape &s) {
  int n = 0;
  for (TopExp_Explorer ex(s, TopAbs_SOLID); ex.More(); ex.Next()) ++n;
  return n;
}

inline double volume(const TopoDS_Shape &s) {
  GProp_GProps g;
  BRepGProp::VolumeProperties(s, g);
  return g.Mass();
}

inline TopoDS_Shape copy(const TopoDS_Shape &s) { return BRepBuilderAPI_Copy(s, false).Shape(); }

// A section that leaves the plane of its frame, as it does on a surface curving
// along the edge, gets no cap. A boolean with the open shell left is garbage, a
// 1.1 mm3 tool had nothing in common with the body and still cut 15 mm3 from
// it, and the retries around it spent 15 s before giving up.
inline bool closed_solid(const TopoDS_Shape &s) {
  if (solid_count(s) == 0) return false;
  TopTools_IndexedDataMapOfShapeListOfShape m;
  TopExp::MapShapesAndAncestors(s, TopAbs_EDGE, TopAbs_FACE, m);
  for (int i = 1; i <= m.Extent(); ++i)
    if (m(i).Extent() < 2 && !BRep_Tool::Degenerated(TopoDS::Edge(m.FindKey(i)))) return false;
  return true;
}

constexpr double LOFT_PLANE_TOL = 1e-6;

// ThruSections caps each end of a loft with a plane through the end wire, else
// with a face the wire alone makes (its PerformPlan). A section with neither
// leaves the loft open, and every section on a surface curving along the edge
// is like that, so the first one is checked before sampling the rest.
inline bool cappable(const TopoDS_Wire &w) {
  return BRepBuilderAPI_FindPlane(w, LOFT_PLANE_TOL).Found() || BRepBuilderAPI_MakeFace(w).IsDone();
}

struct Side {
  TopoDS_Face face;
  BRepGProp_Face props;
  Handle(Geom_Surface) surf;
  bool planar;
  BRepAdaptor_Curve2d pcurve;
  Opt<double> limit;
  // Sections stand square to the path of the ball's centre rather than to the edge: on faces that turn along the
  // edge as fast as the mitre between two rounds, no ball in the plane square to the edge rests on both.
  bool follow_centres = false;
  // Bends across the edge under a G2 or G3 round, whose section then takes that bend up.
  bool curved = false;
  int inward_sign = 1;
  gp_Vec inward_cached;
  gp_Vec normal_on_edge_cached;
  double parameter = 0;

  Side(const TopoDS_Face &f, const TopoDS_Edge &edge)
      : face(f), props(f), surf(BRep_Tool::Surface(f)),
        planar(BRepAdaptor_Surface(f).GetType() == GeomAbs_Plane), pcurve(edge, f) {}

  gp_Vec normal_uv(double u, double v) {
    gp_Pnt p;
    gp_Vec n;
    props.Normal(u, v, p, n);
    if (n.Magnitude() < 1e-12) throw err("a face normal degenerates along the edge");
    return n.Normalized();
  }

  gp_Vec normal_on_edge(double t) {
    gp_Pnt2d uv = pcurve.Value(t);
    return normal_uv(uv.X(), uv.Y());
  }

  Opt<std::pair<gp_Pnt, gp_Vec>> foot(const gp_Pnt &pnt) {
    if (planar) return {};
    GeomAPI_ProjectPointOnSurf proj(pnt, surf);
    if (proj.NbPoints() == 0) return {};
    double u, v;
    proj.LowerDistanceParameters(u, v);
    gp_Pnt q = proj.NearestPoint();
    return std::make_pair(q, normal_uv(u, v));
  }

  bool uv_of(const gp_Pnt &pnt, double &u, double &v) {
    GeomAPI_ProjectPointOnSurf proj(pnt, surf);
    if (proj.NbPoints() == 0) return false;
    proj.LowerDistanceParameters(u, v);
    return true;
  }

  // A point off the surface counts by where it projects, unless `off` says how
  // far from the surface it may lie.
  bool contains(const gp_Pnt &pnt, double tol, double off = -1.0) {
    GeomAPI_ProjectPointOnSurf proj(pnt, surf);
    if (proj.NbPoints() == 0) return false;
    if (off >= 0 && proj.LowerDistance() > off) return false;
    double u, v;
    proj.LowerDistanceParameters(u, v);
    TopAbs_State st = BRepClass_FaceClassifier(face, gp_Pnt2d(u, v), tol).State();
    return st == TopAbs_IN || st == TopAbs_ON;
  }
};

using Sides = std::vector<std::unique_ptr<Side>>;

inline std::vector<TopoDS_Face> faces_of(const TopoDS_Shape &shape, const TopoDS_Shape &edge) {
  TopTools_IndexedDataMapOfShapeListOfShape m;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, m);
  int idx = m.FindIndex(edge);
  if (idx == 0) throw err("the edge is not on this body");
  std::vector<TopoDS_Face> uniq;
  for (TopTools_ListOfShape::Iterator it(m.FindFromIndex(idx)); it.More(); it.Next()) {
    bool seen = false;
    for (const TopoDS_Face &g : uniq) seen = seen || it.Value().IsSame(g);
    if (!seen) uniq.push_back(TopoDS::Face(it.Value()));
  }
  if (uniq.size() != 2) throw err("the edge does not sit between two faces");
  return uniq;
}

inline Opt<gp_Vec> solve3(const double rows[3][3], const double rhs[3]) {
  double a = rows[0][0], b = rows[0][1], c = rows[0][2];
  double d = rows[1][0], e = rows[1][1], f = rows[1][2];
  double g = rows[2][0], h = rows[2][1], i = rows[2][2];
  double det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
  if (std::abs(det) < 1e-14) return {};
  double x = (rhs[0] * (e * i - f * h) - b * (rhs[1] * i - f * rhs[2]) + c * (rhs[1] * h - e * rhs[2])) / det;
  double y = (a * (rhs[1] * i - f * rhs[2]) - rhs[0] * (d * i - f * g) + c * (d * rhs[2] - rhs[1] * g)) / det;
  double z = (a * (e * rhs[2] - rhs[1] * h) - b * (d * rhs[2] - rhs[1] * g) + rhs[0] * (d * h - e * g)) / det;
  return gp_Vec(x, y, z);
}

struct Ball {
  gp_Vec C;
  gp_Vec feet[2];
  gp_Pnt2d uv[2];
  gp_Vec normals[2];
  bool rests = true;
};

inline bool solve4(double A[4][4], double b[4], double x[4]) {
  int idx[4] = {0, 1, 2, 3};
  for (int c = 0; c < 4; ++c) {
    int piv = c;
    for (int i = c + 1; i < 4; ++i)
      if (std::abs(A[idx[i]][c]) > std::abs(A[idx[piv]][c])) piv = i;
    std::swap(idx[c], idx[piv]);
    double d = A[idx[c]][c];
    if (std::abs(d) < 1e-14) return false;
    for (int i = c + 1; i < 4; ++i) {
      double f = A[idx[i]][c] / d;
      for (int j = c; j < 4; ++j) A[idx[i]][j] -= f * A[idx[c]][j];
      b[idx[i]] -= f * b[idx[c]];
    }
  }
  for (int c = 3; c >= 0; --c) {
    double acc = b[idx[c]];
    for (int j = c + 1; j < 4; ++j) acc -= A[idx[c]][j] * x[j];
    x[c] = acc / A[idx[c]][c];
  }
  return true;
}

// Solved on the faces' own parameters, grown from a small ball: a nearest point projection loses the contact
// where a face curves tighter than the ball in some direction, as a G2 round does at its middle.
inline Opt<Ball> ball_on_centres(const gp_Vec &Pv, const gp_Vec &T, Sides &sides, int s, double r) {
  double x[4], span[4];
  for (int k = 0; k < 2; ++k) {
    if (sides[0]->curved || sides[1]->curved) {
      auto uv = sides[k]->pcurve.Value(sides[k]->parameter);
      x[2 * k] = uv.X();
      x[2 * k + 1] = uv.Y();
    } else {
      GeomAPI_ProjectPointOnSurf proj(P(Pv), sides[k]->surf);
      if (proj.NbPoints() == 0) return {};
      proj.LowerDistanceParameters(x[2 * k], x[2 * k + 1]);
    }
    double u0, u1, v0, v1;
    sides[k]->props.Bounds(u0, u1, v0, v1);
    span[2 * k] = std::isfinite(u1 - u0) ? std::max(u1 - u0, 1e-6) : 1.0;
    span[2 * k + 1] = std::isfinite(v1 - v0) ? std::max(v1 - v0, 1e-6) : 1.0;
  }
  Ball b;
  auto eval = [&](const double at[4], double rad, Ball &out, double g[4]) {
    gp_Vec c[2];
    for (int k = 0; k < 2; ++k) {
      gp_Pnt p;
      gp_Vec n;
      sides[k]->props.Normal(at[2 * k], at[2 * k + 1], p, n);
      if (n.Magnitude() < 1e-12) return false;
      n.Normalize();
      out.feet[k] = V(p);
      out.uv[k] = gp_Pnt2d(at[2 * k], at[2 * k + 1]);
      out.normals[k] = n;
      c[k] = V(p) - n.Multiplied(s * rad);
    }
    gp_Vec a = out.normals[0].Crossed(out.normals[1]);
    a = a.Magnitude() > 1e-3 ? a.Normalized().Multiplied(a.Dot(T) < 0 ? -1.0 : 1.0) : T;
    out.C = (c[0] + c[1]).Multiplied(0.5);
    gp_Vec d = c[0] - c[1];
    g[0] = d.X();
    g[1] = d.Y();
    g[2] = d.Z();
    g[3] = (out.C - Pv).Dot(a);
    return true;
  };
  auto norm = [](const double g[4]) { return std::sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2] + g[3] * g[3]); };
  auto newton = [&](double at[4], double rad, Ball &out) {
    double g[4];
    if (!eval(at, rad, out, g)) return false;
    for (int it = 0; it < 30; ++it) {
      if (norm(g) < 1e-10 * std::max(rad, 1.0)) return true;
      double J[4][4], rhs[4] = {-g[0], -g[1], -g[2], -g[3]}, dx[4];
      for (int j = 0; j < 4; ++j) {
        double probe[4] = {at[0], at[1], at[2], at[3]}, gd[4];
        double h = 1e-7 * span[j];
        probe[j] += h;
        Ball scratch;
        if (!eval(probe, rad, scratch, gd)) return false;
        for (int i = 0; i < 4; ++i) J[i][j] = (gd[i] - g[i]) / h;
      }
      if (!solve4(J, rhs, dx)) return false;
      bool better = false;
      for (double lam = 1.0; lam > 1e-3 && !better; lam /= 2) {
        double next[4], gn[4];
        for (int j = 0; j < 4; ++j) next[j] = at[j] + lam * dx[j];
        Ball cand;
        if (eval(next, rad, cand, gn) && norm(gn) < norm(g)) {
          for (int j = 0; j < 4; ++j) {
            at[j] = next[j];
            g[j] = gn[j];
          }
          out = cand;
          better = true;
        }
      }
      if (!better) return false;
    }
    return false;
  };
  double done = 0.0, step = r / 8;
  while (done < r && step > r * 1e-4) {
    double trial[4] = {x[0], x[1], x[2], x[3]};
    double rad = std::min(r, done + step);
    Ball got;
    if (newton(trial, rad, got)) {
      for (int j = 0; j < 4; ++j) x[j] = trial[j];
      b = got;
      done = rad;
      step *= 1.5;
    } else {
      step /= 2;
    }
  }
  if (done < r) return {};
  return b;
}

inline std::string changing_message(int cont) {
  std::string g = cont >= 3 ? "G3" : "G2";
  return g + " needs faces that keep one shape along a curved edge. This edge's faces change along it, use G1 here.";
}

inline Ball ball(const gp_Pnt &Pp, const gp_Vec &T, Sides &sides, gp_Vec n0[2], int s, double r, int cont) {
  gp_Vec Pv = V(Pp);
  if (sides[0]->follow_centres) {
    auto b = ball_on_centres(Pv, T, sides, s, r);
    if (b) return *b;
    if (sides[0]->curved || sides[1]->curved) throw err(changing_message(cont));
  }
  Ball out;
  out.feet[0] = Pv;
  out.feet[1] = Pv;
  out.normals[0] = n0[0];
  out.normals[1] = n0[1];
  const bool curved = sides[0]->curved || sides[1]->curved;
  for (int it = 0; it < (curved ? 60 : 4); ++it) {
    double rows[3][3] = {{out.normals[0].X(), out.normals[0].Y(), out.normals[0].Z()},
                         {out.normals[1].X(), out.normals[1].Y(), out.normals[1].Z()},
                         {T.X(), T.Y(), T.Z()}};
    double rhs[3] = {out.feet[0].Dot(out.normals[0]) - s * r, out.feet[1].Dot(out.normals[1]) - s * r, Pv.Dot(T)};
    auto nxt = solve3(rows, rhs);
    if (!nxt) throw err("the faces are parallel here, there is no corner to round");
    double step = it > 0 ? (*nxt - out.C).Magnitude() : r;
    out.C = *nxt;
    if (curved && step < 1e-13 * std::max(r, 1.0)) break;
    bool moved = false;
    for (int k = 0; k < 2; ++k) {
      auto got = sides[k]->foot(P(out.C));
      if (!got) {
        out.feet[k] = out.C + out.normals[k].Multiplied(s * r);
        out.rests = out.rests && !sides[k]->curved;
        continue;
      }
      gp_Vec n = got->second;
      if (n.Dot(out.normals[k]) < 0) n.Reverse();
      out.feet[k] = V(got->first);
      out.normals[k] = n;
      moved = true;
    }
    if (!moved) break;
  }
  if (curved)
    for (int k = 0; k < 2; ++k)
      out.rests = out.rests && std::abs((out.feet[k] - out.C).Dot(out.normals[k]) * s - r) < 1e-6 * r;
  return out;
}

inline TopoDS_Wire make_wire(const std::vector<gp_Pnt> &points, const Handle(Geom_Curve) & curve) {
  BRepBuilderAPI_MakeWire mk;
  for (size_t i = 0; i + 1 < points.size(); ++i) {
    if (points[i].Distance(points[i + 1]) < Precision::Confusion()) continue;
    // From the pointer: GCC will not apply OCCT's templated upcast operator
    // to this copy initialisation, which MSVC accepts.
    Handle(Geom_Curve) seg(GC_MakeSegment(points[i], points[i + 1]).Value().get());
    mk.Add(BRepBuilderAPI_MakeEdge(seg).Edge());
  }
  mk.Add(BRepBuilderAPI_MakeEdge(curve).Edge());
  if (!mk.IsDone()) throw err("the blend section did not close");
  return mk.Wire();
}

inline std::vector<gp_Pnt> skin(Side &side, const gp_Vec &normal, const gp_Pnt &a, const gp_Pnt &b, double offset,
                                double reach) {
  std::vector<gp_Pnt> out;
  for (int j = 0; j <= SKIN_STEPS; ++j) {
    gp_Pnt q = P(V(a) + (V(b) - V(a)).Multiplied(static_cast<double>(j) / SKIN_STEPS));
    gp_Pnt foot = q;
    gp_Vec n = normal;
    auto got = side.foot(q);
    if (got && got->first.Distance(q) < reach) {
      foot = got->first;
      n = got->second;
      if (n.Dot(normal) < 0) n.Reverse();
    }
    out.push_back(P(V(foot) + n.Multiplied(offset)));
  }
  return out;
}

inline gp_Pnt corner(const gp_Pnt &Q1, const gp_Pnt &Q2, const gp_Vec &n1, const gp_Vec &n2, const gp_Pnt &Pp) {
  gp_Vec w1 = V(Pp) - V(Q1);
  w1 = w1 - n1.Multiplied(w1.Dot(n1));
  gp_Vec w2 = V(Pp) - V(Q2);
  w2 = w2 - n2.Multiplied(w2.Dot(n2));
  if (w1.Magnitude() < 1e-9 || w2.Magnitude() < 1e-9) return Pp;
  w1.Normalize();
  w2.Normalize();
  gp_Vec d = V(Q1) - V(Q2);
  double a = w1.Dot(w1), b = w1.Dot(w2), e = w2.Dot(w2);
  double c = w1.Dot(d), f = w2.Dot(d);
  double den = a * e - b * b;
  if (std::abs(den) < 1e-12) return Pp;
  double t1 = (b * f - c * e) / den;
  double t2 = (a * f - b * c) / den;
  return P((V(Q1) + w1.Multiplied(t1) + V(Q2) + w2.Multiplied(t2)).Multiplied(0.5));
}

inline bool clamp_to_axis(gp_Pnt Q[2], const gp_Pnt &K, const gp_Pnt &Pp, const gp_Ax1 &axis) {
  gp_Vec loc(axis.Location().XYZ()), d(axis.Direction());
  auto radial = [&](const gp_Pnt &p) {
    gp_Vec w = V(p) - loc;
    return w - d.Multiplied(w.Dot(d));
  };
  gp_Vec out = radial(Pp);
  if (out.Magnitude() < 1e-9) return false;
  out.Normalize();
  double rk = radial(K).Dot(out);
  bool moved = false;
  for (int k = 0; k < 2; ++k) {
    double rq = radial(Q[k]).Dot(out);
    if (rq >= 0 || rk <= 0) continue;
    double t = rk / (rk - rq);
    Q[k] = P(V(K) + (V(Q[k]) - V(K)).Multiplied(t));
    moved = true;
  }
  return moved;
}

struct Contacts {
  gp_Pnt Q[2];
  gp_Pnt K;
  Opt<gp_Vec> C;
  gp_Vec normals[2];
  Bend bend[2];
  bool rests = true;
};

inline Contacts contacts(const gp_Pnt &Pp, const gp_Vec &T, Sides &sides, int s, bool chamfer, double size,
                         double size2, int cont) {
  gp_Vec n1 = sides[0]->normal_on_edge_cached, n2 = sides[1]->normal_on_edge_cached;
  Contacts out;
  if (chamfer) {
    double ds[2] = {size, (size2 != 0 && !std::isnan(size2)) ? size2 : size};
    for (int k = 0; k < 2; ++k) {
      gp_Pnt q = P(V(Pp) + sides[k]->inward_cached.Multiplied(ds[k]));
      auto got = sides[k]->foot(q);
      out.Q[k] = got ? got->first : q;
    }
    out.K = Pp;
    out.normals[0] = n1;
    out.normals[1] = n2;
    return out;
  }
  double r = size * setback_of(cont);
  gp_Vec n0[2] = {n1, n2};
  Ball b = ball(Pp, T, sides, n0, s, r, cont);
  out.Q[0] = P(b.feet[0]);
  out.Q[1] = P(b.feet[1]);
  out.C = b.C;
  out.normals[0] = b.normals[0];
  out.normals[1] = b.normals[1];
  out.K = corner(out.Q[0], out.Q[1], b.normals[0], b.normals[1], Pp);
  out.rests = b.rests;
  for (int k = 0; k < 2 && cont >= 2; ++k) {
    if (!sides[k]->curved) continue;
    gp_Vec t = V(out.K) - V(out.Q[k]);
    double u = b.uv[k].X(), v = b.uv[k].Y();
    out.rests = out.rests && t.Magnitude() > 1e-12 && (sides[k]->follow_centres || sides[k]->uv_of(out.Q[k], u, v)) &&
                bend_at(sides[k]->surf, u, v, out.normals[k], t.Normalized(), out.bend[k]);
  }
  return out;
}

// Lifts the poles nearest one contact off its tangent line, so that the section leaves the face with the face's own
// curvature, and under G3 with its rate too. G2 has no say over the fourth pole, it follows the face only where that
// bends towards the ball: there a round fits up to 0.20 of the face's radius rather than 0.13, on a scoop less would.
inline void lift_leg(std::vector<gp_Vec> &ps, bool back, const gp_Vec &n, const Bend &b, int s, int cont) {
  if (b.k == 0 && b.rate == 0) return;
  const int N = static_cast<int>(ps.size()) - 1;
  auto at = [&](int i) -> gp_Vec & { return ps[back ? N - i : i]; };
  gp_Vec t = at(1) - at(0);
  double x1 = t.Magnitude();
  if (x1 < 1e-15) return;
  double x2 = (at(2) - at(0)).Dot(t) / x1;
  double a1 = N * x1, a2 = N * (N - 1) / 2.0 * (x2 - 2 * x1), c3 = N * (N - 1) * (N - 2) / 6.0;
  double y2 = b.k * N * x1 * x1 / (N - 1);
  double y3 = 3 * y2 + (b.k * a1 * a2 + (cont >= 3 ? b.rate : 0.0) * a1 * a1 * a1 / 6) / c3;
  at(2) = at(2) + n.Multiplied(y2);
  if (cont >= 3 || b.k * s < 0) at(3) = at(3) + n.Multiplied(y3);
}

// The G2 or G3 section of an edge with a face that bends across it, from the second contact to the first.
inline std::vector<gp_Vec> bent_poles(const Contacts &c, int s, int cont, double profile) {
  std::vector<gp_Vec> ps = cont >= 3 ? g3_poles(V(c.Q[1]), V(c.K), V(c.Q[0]), profile)
                                     : g2_poles(V(c.Q[1]), V(c.K), V(c.Q[0]), profile);
  lift_leg(ps, false, c.normals[1], c.bend[1], s, cont);
  lift_leg(ps, true, c.normals[0], c.bend[0], s, cont);
  return ps;
}

inline gp_Vec bezier_point(std::vector<gp_Vec> ps, double t) {
  for (size_t n = ps.size(); n > 1; --n)
    for (size_t i = 0; i + 1 < n; ++i) ps[i] = ps[i].Multiplied(1 - t) + ps[i + 1].Multiplied(t);
  return ps[0];
}

inline void face_limits(const gp_Pnt &Pp, const gp_Vec &T, Sides &sides, int s, bool chamfer, double size,
                        double size2, int cont) {
  for (auto &side : sides) side->limit.reset();
  if (s > 0) return;
  Contacts c = contacts(Pp, T, sides, s, chamfer, size, size2, cont);
  double tol = 1e-6;
  for (int k = 0; k < 2; ++k) {
    Side &side = *sides[k];
    if (side.contains(c.Q[k], tol)) continue;
    double lo = 0.0, hi = 1.0;
    for (int i = 0; i < 24; ++i) {
      double mid = 0.5 * (lo + hi);
      if (side.contains(P(V(c.K) + (V(c.Q[k]) - V(c.K)).Multiplied(mid)), tol))
        lo = mid;
      else
        hi = mid;
    }
    double span = c.Q[k].Distance(c.K);
    if (lo * span > 1e-6) side.limit = std::max(lo * span - std::min(1e-3 * size, 1e-2), 0.5 * lo * span);
  }
}

inline bool clamp_to_limits(gp_Pnt Q[2], const gp_Pnt &K, Sides &sides) {
  bool moved = false;
  for (int k = 0; k < 2; ++k) {
    Side &side = *sides[k];
    double span = Q[k].Distance(K);
    if (!side.limit || span <= *side.limit) continue;
    gp_Pnt q = P(V(K) + (V(Q[k]) - V(K)).Multiplied(*side.limit / span));
    auto got = side.foot(q);
    Q[k] = got ? got->first : q;
    moved = true;
  }
  return moved;
}

inline Handle(Geom_Curve) make_conic(const gp_Pnt &Q0, const gp_Pnt &K, const gp_Pnt &Q1, double weight) {
  TColgp_Array1OfPnt poles(1, 3);
  poles.SetValue(1, Q0);
  poles.SetValue(2, K);
  poles.SetValue(3, Q1);
  TColStd_Array1OfReal weights(1, 3);
  weights.SetValue(1, 1.0);
  weights.SetValue(2, weight);
  weights.SetValue(3, 1.0);
  return new Geom_BezierCurve(poles, weights);
}

struct Section {
  TopoDS_Wire wire;
  gp_Vec inner;
};

inline Section section(const gp_Pnt &Pp, const gp_Vec &T, Sides &sides, int s, bool chamfer, double size,
                       double size2, int cont, double profile, const gp_Ax1 *axis, double margin) {
  gp_Vec n1 = sides[0]->normal_on_edge_cached, n2 = sides[1]->normal_on_edge_cached;
  double c = std::max(-1.0, std::min(1.0, n1.Dot(n2)));
  if (1 + c < 1e-3) throw err("the faces fold back on each other here");
  gp_Vec m = (n1 + n2).Multiplied(1.0 / (1 + c));
  Contacts ct = contacts(Pp, T, sides, s, chamfer, size, size2, cont);
  if (sides[0]->follow_centres && !ct.rests) throw err(changing_message(cont));
  gp_Pnt *Q = ct.Q;
  Handle(Geom_Curve) curve;
  if (chamfer) {
    if (axis != nullptr) clamp_to_axis(Q, Pp, Pp, *axis);
    clamp_to_limits(Q, Pp, sides);
    curve = GC_MakeSegment(Q[1], Q[0]).Value();
  } else {
    gp_Pnt K = ct.K;
    bool clamped = axis != nullptr && clamp_to_axis(Q, K, Pp, *axis);
    clamped = clamp_to_limits(Q, K, sides) || clamped;
    double k = conic_weight_scale(profile);
    if (cont >= 2 && (sides[0]->curved || sides[1]->curved)) {
      std::vector<gp_Vec> ps = bent_poles(ct, s, cont, profile);
      TColgp_Array1OfPnt poles(1, static_cast<int>(ps.size()));
      for (size_t j = 0; j < ps.size(); ++j) poles.SetValue(static_cast<int>(j) + 1, P(ps[j]));
      curve = new Geom_BezierCurve(poles);
    } else if (cont >= 3) {
      std::vector<gp_Vec> ps = g3_poles(V(Q[1]), V(K), V(Q[0]), profile);
      TColgp_Array1OfPnt poles(1, static_cast<int>(ps.size()));
      for (size_t j = 0; j < ps.size(); ++j) poles.SetValue(static_cast<int>(j) + 1, P(ps[j]));
      curve = new Geom_BezierCurve(poles);
    } else if (cont == 2 && std::abs(profile) < 1e-12) {
      TColgp_Array1OfPnt poles(1, 5);
      poles.SetValue(1, Q[1]);
      poles.SetValue(2, P(V(Q[1]) + (V(K) - V(Q[1])).Multiplied(1 - G2_TENSION)));
      poles.SetValue(3, K);
      poles.SetValue(4, P(V(Q[0]) + (V(K) - V(Q[0])).Multiplied(1 - G2_TENSION)));
      poles.SetValue(5, Q[0]);
      curve = new Geom_BezierCurve(poles);
    } else if (cont == 2) {
      std::vector<gp_Vec> ps = g2_poles(V(Q[1]), V(K), V(Q[0]), profile);
      TColgp_Array1OfPnt poles(1, static_cast<int>(ps.size()));
      for (size_t j = 0; j < ps.size(); ++j) poles.SetValue(static_cast<int>(j) + 1, P(ps[j]));
      curve = new Geom_BezierCurve(poles);
    } else if (clamped || std::abs(k - 1.0) > 1e-9) {
      gp_Vec a = V(Q[0]) - V(K), b = V(Q[1]) - V(K);
      if (a.Magnitude() < 1e-9 || b.Magnitude() < 1e-9) throw err("the blend centre sits on the edge");
      curve = make_conic(Q[1], K, Q[0], std::sin(a.Angle(b) / 2) * k);
    } else {
      gp_Vec toward = V(Pp) - *ct.C;
      if (toward.Magnitude() < 1e-12) throw err("the blend centre sits on the edge");
      gp_Pnt mid = P(*ct.C + toward.Normalized().Multiplied(size));
      curve = GC_MakeArcOfCircle(Q[1], mid, Q[0]).Value();
    }
  }
  double reach = std::max({Q[0].Distance(Pp), Q[1].Distance(Pp), size});
  double e = std::max(0.02 * size, 0.01) * margin;
  gp_Pnt K = P(V(Pp) + m.Multiplied(s * e));
  std::vector<gp_Pnt> run = {Q[0]};
  std::vector<gp_Pnt> sk0 = skin(*sides[0], ct.normals[0], Q[0], Pp, s * e, reach);
  run.insert(run.end(), sk0.begin(), sk0.end() - 1);
  run.push_back(K);
  std::vector<gp_Pnt> sk1 = skin(*sides[1], ct.normals[1], Pp, Q[1], s * e, reach);
  run.insert(run.end(), sk1.begin() + 1, sk1.end());
  if (sides[0]->follow_centres && (sides[0]->curved || sides[1]->curved)) {
    gp_Vec a = ct.normals[0].Crossed(ct.normals[1]);
    if (a.Magnitude() < 1e-8) throw err(changing_message(cont));
    a.Normalize();
    for (size_t j = 1; j < run.size(); ++j)
      run[j].Translate(a.Multiplied((V(Pp) - V(run[j])).Dot(a)));
  }
  run.push_back(Q[1]);
  gp_Vec inner = chamfer ? (V(Q[0]) + V(Q[1])).Multiplied(0.5) : *ct.C;
  // GC_Make* hand back a null curve in a release build of OCCT, where MakeEdge then reads through it.
  if (curve.IsNull()) throw err("the blend section did not close");
  return {make_wire(run, curve), inner};
}

inline int convexity(const gp_Pnt &Pp, const gp_Vec &T, Sides &sides, const gp_Vec &n1, const gp_Vec &n2,
                     double tol) {
  double step = std::max(tol * 20, 1e-4);
  const gp_Vec ns[2] = {n1, n2};
  for (int k = 0; k < 2; ++k) {
    gp_Vec d = ns[k].Crossed(T);
    if (d.Magnitude() < 1e-12) throw err("the edge runs along a face normal");
    d.Normalize();
    sides[k]->inward_sign = 1;
    // The classifier takes `tol` in the face's parameters, where on a long B-spline face both steps can land ON
    // the edge, so a step that tells nothing is taken again longer.
    bool ahead = sides[k]->contains(P(V(Pp) + d.Multiplied(step)), tol);
    for (double longer = step; longer <= 100 * step; longer *= 10) {
      bool at = sides[k]->contains(P(V(Pp) + d.Multiplied(longer)), tol);
      if (at != sides[k]->contains(P(V(Pp) - d.Multiplied(longer)), tol)) {
        ahead = at;
        break;
      }
    }
    if (!ahead) {
      d.Reverse();
      sides[k]->inward_sign = -1;
    }
    sides[k]->inward_cached = d;
  }
  return sides[0]->inward_cached.Dot(n2) < 0 ? 1 : -1;
}

// --- sampling and classification -------------------------------------------

inline void points_inside(const TopoDS_Shape &tool, bool verify, const std::function<bool(const gp_Pnt &)> &yield) {
  Bnd_Box box;
  BRepBndLib::Add(tool, box);
  if (box.IsVoid()) return;
  double depth = 1e-3 * std::sqrt(box.SquareExtent());
  std::unique_ptr<BRepClass3d_SolidClassifier> cls;
  if (verify) cls.reset(new BRepClass3d_SolidClassifier(tool));
  for (TopExp_Explorer ex(tool, TopAbs_FACE); ex.More(); ex.Next()) {
    TopoDS_Face f = TopoDS::Face(ex.Current());
    double u0, u1, v0, v1;
    BRepTools::UVBounds(f, u0, u1, v0, v1);
    BRepGProp_Face props(f);
    const double ab[3][2] = {{0.5, 0.5}, {0.3, 0.7}, {0.7, 0.3}};
    for (auto &q : ab) {
      gp_Pnt pt;
      gp_Vec n;
      props.Normal(u0 + (u1 - u0) * q[0], v0 + (v1 - v0) * q[1], pt, n);
      if (n.Magnitude() < 1e-12) continue;
      gp_Pnt p = P(V(pt) - n.Normalized().Multiplied(depth));
      if (!verify) {
        if (!yield(p)) return;
        continue;
      }
      cls->Perform(p, 1e-9);
      if (cls->State() == TopAbs_IN) {
        if (!yield(p)) return;
      }
    }
  }
}

struct NearTools {
  struct Entry {
    Bnd_Box box;
    TopoDS_Shape tool;
    std::unique_ptr<BRepClass3d_SolidClassifier> cls;
  };
  std::vector<Entry> boxes;

  explicit NearTools(const std::vector<TopoDS_Shape> &tools) {
    for (const TopoDS_Shape &t : tools) {
      Bnd_Box box;
      BRepBndLib::Add(t, box);
      if (!box.IsVoid()) {
        box.Enlarge(1e-3);
        boxes.push_back({box, t, nullptr});
      }
    }
  }

  bool hit(const gp_Pnt &p, const std::function<bool(TopAbs_State)> &test) {
    for (auto &e : boxes) {
      if (e.box.IsOut(p)) continue;
      if (!e.cls) e.cls.reset(new BRepClass3d_SolidClassifier(e.tool));
      e.cls->Perform(p, 1e-9);
      if (test(e.cls->State())) return true;
    }
    return false;
  }
};

inline bool sane_volume(const TopoDS_Shape &shape) {
  double mass = volume(shape);
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  if (box.IsVoid()) return false;
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  double b = (x1 - x0) * (y1 - y0) * (z1 - z0);
  return std::isfinite(mass) && 1e-6 * b < mass && mass <= 1.01 * b;
}

inline bool within_by(const TopoDS_Shape &shape, const TopoDS_Shape &trim, bool verify) {
  BRepClass3d_SolidClassifier cls(trim);
  bool ok = true;
  points_inside(shape, verify, [&](const gp_Pnt &p) {
    cls.Perform(p, 1e-6);
    if (cls.State() == TopAbs_OUT) {
      ok = false;
      return false;
    }
    return true;
  });
  return ok;
}

inline bool within(const TopoDS_Shape &shape, const TopoDS_Shape &trim) {
  return within_by(shape, trim, false) || within_by(shape, trim, true);
}

inline bool inside_point(const TopoDS_Shape &tool, const TopoDS_Shape &trim) {
  BRepClass3d_SolidClassifier trim_cls(trim);
  bool result = false;
  points_inside(tool, true, [&](const gp_Pnt &p) {
    trim_cls.Perform(p, 1e-9);
    result = trim_cls.State() == TopAbs_IN;
    return false;
  });
  return result;
}

inline TopoDS_Shape grown(const TopoDS_Shape &solid, double factor) {
  GProp_GProps g;
  BRepGProp::VolumeProperties(solid, g);
  gp_Trsf tr;
  tr.SetScale(g.CentreOfMass(), 1.0 + factor);
  return BRepBuilderAPI_Transform(solid, tr, true).Shape();
}

inline TopoDS_Shape shrunk(const TopoDS_Shape &solid, double by) {
  Bnd_Box box;
  BRepBndLib::Add(solid, box);
  if (box.IsVoid()) return solid;
  return grown(solid, -std::min(1e-3, by / std::max(std::sqrt(box.SquareExtent()), 1e-9)));
}

inline std::vector<TopoDS_Shape> loose_pieces(const TopoDS_Shape &out, const TopoDS_Shape &base,
                                              const std::vector<TopoDS_Shape> &tools) {
  NearTools nearby(tools);
  std::vector<TopoDS_Shape> loose;
  std::vector<std::pair<double, TopoDS_Shape>> solids;
  for (TopExp_Explorer ex(out, TopAbs_SOLID); ex.More(); ex.Next()) solids.push_back({volume(ex.Current()), ex.Current()});
  std::stable_sort(solids.begin(), solids.end(), [](const auto &a, const auto &b) { return a.first > b.first; });
  size_t skip = static_cast<size_t>(solid_count(base));
  for (size_t i = skip; i < solids.size(); ++i) {
    const TopoDS_Shape &piece = solids[i].second;
    for (bool verify : {false, true}) {
      int inside = 0, checked = 0;
      points_inside(piece, verify, [&](const gp_Pnt &p) {
        inside += nearby.hit(p, [](TopAbs_State st) { return st == TopAbs_IN; }) ? 1 : 0;
        checked += 1;
        return checked < 12;
      });
      if (checked && inside * 2 > checked) {
        loose.push_back(piece);
        break;
      }
    }
  }
  return loose;
}

inline TopoDS_Shape boolean(Op op, const TopoDS_Shape &base, const std::vector<TopoDS_Shape> &tools, double fuzz) {
  std::unique_ptr<BRepAlgoAPI_BooleanOperation> alg;
  if (op == Op::Cut)
    alg.reset(new BRepAlgoAPI_Cut());
  else if (op == Op::Fuse)
    alg.reset(new BRepAlgoAPI_Fuse());
  else
    alg.reset(new BRepAlgoAPI_Common());
  TopTools_ListOfShape a, b;
  a.Append(base);
  for (const TopoDS_Shape &t : tools) b.Append(t);
  alg->SetArguments(a);
  alg->SetTools(b);
  alg->SetFuzzyValue(fuzz);
  alg->SetRunParallel(true);
  check_cancel();
  alg->Build(next_range());
  check_cancel();
  if (!alg->IsDone()) throw err("the blend would not combine with the body");
  TopoDS_Shape out = alg->Shape();
  if (op == Op::Cut && solid_count(out) > solid_count(base)) {
    std::vector<TopoDS_Shape> loose = loose_pieces(out, base, tools);
    if (!loose.empty()) {
      TopoDS_Compound kept;
      BRep_Builder builder;
      builder.MakeCompound(kept);
      for (TopExp_Explorer ex(out, TopAbs_SOLID); ex.More(); ex.Next()) {
        bool isloose = false;
        for (const TopoDS_Shape &piece : loose) isloose = isloose || ex.Current().IsSame(piece);
        if (!isloose) builder.Add(kept, ex.Current());
      }
      out = kept;
    }
  }
  return out;
}

inline bool bounded(const TopoDS_Shape &shape) {
  BRepClass3d_SolidClassifier cls(shape);
  cls.PerformInfinitePoint(1e-7);
  return cls.State() == TopAbs_OUT;
}

inline bool has_strip(const TopoDS_Shape &shape, const TopoDS_Shape &base) {
  TopTools_IndexedMapOfShape old;
  TopExp::MapShapes(base, TopAbs_FACE, old);
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Shape &f = ex.Current();
    if (old.Contains(f) || BRepAdaptor_Surface(TopoDS::Face(f)).GetType() != GeomAbs_BSplineSurface) continue;
    GProp_GProps g;
    BRepGProp::SurfaceProperties(f, g);
    if (std::abs(g.Mass()) > 1e-3) continue;
    GProp_GProps l;
    BRepGProp::LinearProperties(f, l);
    if (l.Mass() > 1.0) return true;
  }
  return false;
}

inline bool sound(const TopoDS_Shape &shape, const TopoDS_Shape *base = nullptr) {
  return solid_count(shape) > 0 && valid_shape(shape) && bounded(shape) && sane_volume(shape) &&
         (base == nullptr || !has_strip(shape, *base));
}

inline bool kept_base(const TopoDS_Shape &base, const TopoDS_Shape &out, const std::vector<TopoDS_Shape> &tools,
                      bool verify = true, int most = 24) {
  BRepClass3d_SolidClassifier oc(out);
  NearTools nearby(tools);
  int checked = 0, lost = 0;
  points_inside(base, verify, [&](const gp_Pnt &p) {
    if (nearby.hit(p, [](TopAbs_State st) { return st != TopAbs_OUT; })) return true;
    oc.Perform(p, 1e-9);
    checked += 1;
    lost += oc.State() != TopAbs_IN ? 1 : 0;
    return checked < most;
  });
  return lost * 2 <= checked;
}

inline bool applied_by(Op op, const TopoDS_Shape &base, const TopoDS_Shape &out,
                       const std::vector<TopoDS_Shape> &tools, bool verify) {
  bool fuse = op == Op::Fuse;
  if (solid_count(out) > solid_count(base) && (fuse || !loose_pieces(out, base, tools).empty())) return false;
  TopAbs_State changed = fuse ? TopAbs_OUT : TopAbs_IN;
  BRepClass3d_SolidClassifier bc(base), oc(out);
  for (size_t ti = 0; ti < tools.size(); ++ti) {
    std::vector<gp_Pnt> landed, missed;
    points_inside(tools[ti], verify, [&](const gp_Pnt &p) {
      bc.Perform(p, 1e-9);
      if (bc.State() != changed) return true;
      oc.Perform(p, 1e-9);
      (oc.State() != changed ? landed : missed).push_back(p);
      return landed.size() + missed.size() < 12;
    });
    if (missed.empty()) continue;
    if (!fuse) {
      if (landed.empty()) return false;
      continue;
    }
    std::vector<TopoDS_Shape> rest;
    for (size_t j = 0; j < tools.size(); ++j)
      if (j != ti) rest.push_back(tools[j]);
    NearTools others(rest);
    auto alone = [&](const gp_Pnt &p) { return !others.hit(p, [](TopAbs_State st) { return st == TopAbs_IN; }); };
    bool any_missed = false, any_landed = false;
    for (const gp_Pnt &p : missed)
      if (alone(p)) {
        any_missed = true;
        break;
      }
    if (any_missed) {
      for (const gp_Pnt &p : landed)
        if (alone(p)) {
          any_landed = true;
          break;
        }
      if (!any_landed) return false;
    }
  }
  return kept_base(base, out, tools, verify);
}

// A face of a cut that lies inside one of the tools is body the cut left behind.
// The tools reach a little past the body, so a face the cut made is on a tool
// and a face that survived is outside every tool. applied_by forgives a missed
// point that another tool also covers, which is exactly where overlapping tools
// leave a corner standing: two tools met on a G2 corner at 19 mm and 1400 mm3
// of the box stayed, with all its old faces.
inline bool left_inside(const TopoDS_Shape &out, const std::vector<TopoDS_Shape> &tools) {
  std::vector<std::pair<Bnd_Box, std::unique_ptr<BRepClass3d_SolidClassifier>>> around;
  for (const TopoDS_Shape &t : tools) {
    Bnd_Box box;
    BRepBndLib::Add(t, box);
    if (box.IsVoid()) continue;
    around.emplace_back(box, std::unique_ptr<BRepClass3d_SolidClassifier>(new BRepClass3d_SolidClassifier(t)));
  }
  const double uv[5][2] = {{0.5, 0.5}, {0.3, 0.7}, {0.7, 0.3}, {0.25, 0.25}, {0.75, 0.75}};
  for (TopExp_Explorer ex(out, TopAbs_FACE); ex.More(); ex.Next()) {
    TopoDS_Face f = TopoDS::Face(ex.Current());
    double u0, u1, v0, v1;
    BRepTools::UVBounds(f, u0, u1, v0, v1);
    BRepAdaptor_Surface surf(f);
    int inside = 0;
    for (auto &q : uv) {
      gp_Pnt2d at(u0 + (u1 - u0) * q[0], v0 + (v1 - v0) * q[1]);
      if (BRepClass_FaceClassifier(f, at, 1e-7).State() != TopAbs_IN) continue;
      gp_Pnt p = surf.Value(at.X(), at.Y());
      for (auto &n : around) {
        if (n.first.IsOut(p)) continue;
        n.second->Perform(p, 1e-4);
        if (n.second->State() == TopAbs_IN) {
          inside += 1;
          break;
        }
      }
    }
    if (inside >= 2) return true;
  }
  return false;
}

inline bool applied(Op op, const TopoDS_Shape &base, const TopoDS_Shape &out, const std::vector<TopoDS_Shape> &tools) {
  if (op == Op::Cut && left_inside(out, tools)) return false;
  return applied_by(op, base, out, tools, false) || applied_by(op, base, out, tools, true);
}

inline TopoDS_Shape boolean_one(Op op, const TopoDS_Shape &base, const TopoDS_Shape &tool, double fuzz) {
  std::vector<std::tuple<TopoDS_Shape, TopoDS_Shape, double>> attempts = {std::make_tuple(base, tool, fuzz),
                                                                          std::make_tuple(base, tool, 0.0)};
  // Edges earlier blends left with a tolerance near 0.03 mm made this 287 mm, and OCCT's boolean then ran for
  // minutes without once polling its progress, so no cancel or heartbeat reached it.
  double coarse = std::min(fuzz * 1000, COARSE_FUZZ_MAX);
  if (coarse > fuzz) attempts.push_back(std::make_tuple(base, tool, coarse));
  if (op == Op::Fuse) attempts.insert(attempts.begin() + 2, std::make_tuple(tool, base, fuzz));
  attempts.push_back(std::make_tuple(base, shrunk(tool, 2e-3), fuzz));
  attempts.push_back(std::make_tuple(base, shrunk(tool, 2e-2), fuzz));
  for (auto &at : attempts) {
    check_cancel();
    TopoDS_Shape out;
    try {
      out = boolean(op, copy(std::get<0>(at)), {copy(std::get<1>(at))}, std::get<2>(at));
    } catch (const SectionError &) {
      continue;
    }
    if (sound(out, &base) && applied(op, base, out, {tool})) return out;
  }
  throw err("the blend would not combine with the body");
}

// The draft pass gives up on the first one-shot boolean that fails, and the full
// pass then runs the same booleans again. When no section was thinned out for
// the draft the tools are identical, so that one-shot is known to fail and
// repeating it cost a whole extra minute on a full G2 corner.
struct OneShotMemo {
  int calls = 0;
  int gave_up_at = -1;
  bool thinned = false;
  bool replay = false;
  bool never = false;
};
inline OneShotMemo &one_shot_memo() {
  static thread_local OneShotMemo m;
  return m;
}

inline TopoDS_Shape boolean_all(Op op, const TopoDS_Shape &base, const std::vector<TopoDS_Shape> &tools, double fuzz,
                                bool one_shot) {
  OneShotMemo &memo = one_shot_memo();
  int call = memo.calls++;
  bool known_bad = tools.size() > 1 && (memo.never || (memo.replay && call == memo.gave_up_at));
  using clock = std::chrono::steady_clock;
  auto started = clock::now();
  auto elapsed = [&]() { return std::chrono::duration<double>(clock::now() - started).count(); };
  if (!known_bad) try {
      TopoDS_Shape out = boolean(op, base, tools, fuzz);
      if (sound(out, &base) && applied(op, base, out, tools)) return out;
    } catch (const SectionError &) {
      if (tools.size() == 1 && !one_shot) throw;
    }
  if (one_shot) {
    memo.gave_up_at = call;
    throw DraftGaveUp("the blend would not combine with the body");
  }
  if (tools.size() == 1) return boolean_one(op, base, tools[0], fuzz);
  double budget = std::max(20.0, 4 * elapsed());
  auto out_of_time = [&]() { return elapsed() > budget; };
  try {
    TopoDS_Shape merged = tools[0];
    for (size_t i = 1; i < tools.size(); ++i) {
      if (out_of_time()) throw err("the blend would not combine with the body");
      merged = boolean_one(Op::Fuse, merged, tools[i], fuzz);
    }
    TopoDS_Shape out = boolean_one(op, base, merged, fuzz);
    if (applied(op, base, out, tools)) return out;
  } catch (const SectionError &) {
  }
  size_t n = tools.size();
  std::vector<std::vector<size_t>> orders(3);
  for (size_t i = 0; i < n; ++i) orders[0].push_back(i);
  for (size_t i = n; i-- > 0;) orders[1].push_back(i);
  for (size_t i = 0; i < n; i += 2) orders[2].push_back(i);
  for (size_t i = 1; i < n; i += 2) orders[2].push_back(i);
  for (auto &order : orders) {
    TopoDS_Shape cur = base;
    std::vector<TopoDS_Shape> pending;
    for (size_t i : order) pending.push_back(tools[i]);
    while (!pending.empty()) {
      std::vector<TopoDS_Shape> failed;
      for (const TopoDS_Shape &t : pending) {
        if (out_of_time()) throw err("the blend would not combine with the body");
        try {
          cur = boolean_one(op, cur, t, fuzz);
        } catch (const SectionError &) {
          failed.push_back(t);
        }
      }
      if (failed.size() == pending.size()) break;
      pending = failed;
    }
    if (pending.empty() && (op != Op::Cut || !left_inside(cur, tools))) return cur;
  }
  throw err("the blend would not combine with the body");
}

// --- trims -------------------------------------------------------------------

struct Trim {
  bool keep_inside;
  TopoDS_Shape solid;
};

inline Opt<Trim> trim_solid(const TopoDS_Face &g, const gp_Pnt &at, double size) {
  GeomAPI_ProjectPointOnSurf proj(at, BRep_Tool::Surface(g));
  if (proj.NbPoints() == 0) return {};
  double u, v;
  proj.LowerDistanceParameters(u, v);
  gp_Pnt p;
  gp_Vec n;
  BRepGProp_Face(g).Normal(u, v, p, n);
  if (n.Magnitude() < 1e-12) return {};
  n.Normalize();
  gp_Pnt body_side = P(V(at) - n.Multiplied(1e-3 * size));
  BRepAdaptor_Surface ad(g);
  GeomAbs_SurfaceType kind = ad.GetType();
  if (kind == GeomAbs_Plane) {
    gp_Dir z(-n.X(), -n.Y(), -n.Z());
    gp_Ax2 ax(p, z);
    gp_Pnt origin = ax.Location().Translated(gp_Vec(ax.XDirection()).Multiplied(-size) +
                                             gp_Vec(ax.YDirection()).Multiplied(-size));
    return Trim{true, BRepPrimAPI_MakeBox(gp_Ax2(origin, z, ax.XDirection()), 2 * size, 2 * size, size).Shape()};
  }
  if (kind == GeomAbs_Cylinder) {
    gp_Cylinder cyl = ad.Cylinder();
    gp_Ax1 axis = cyl.Axis();
    double along = gp_Vec(axis.Location(), at).Dot(gp_Vec(axis.Direction()));
    gp_Pnt base = axis.Location().Translated(gp_Vec(axis.Direction()).Multiplied(along - size));
    TopoDS_Shape solid = BRepPrimAPI_MakeCylinder(gp_Ax2(base, axis.Direction()), cyl.Radius(), 2 * size).Shape();
    return Trim{gp_Lin(axis).Distance(body_side) < cyl.Radius(), solid};
  }
  if (kind == GeomAbs_Sphere) {
    gp_Sphere sph = ad.Sphere();
    TopoDS_Shape solid = BRepPrimAPI_MakeSphere(sph.Location(), sph.Radius()).Shape();
    return Trim{sph.Location().Distance(body_side) < sph.Radius(), solid};
  }
  return {};
}

inline double r6(double x) { return std::round(x * 1e6) / 1e6 + 0.0; }

inline Opt<std::string> surface_key(const TopoDS_Face &face, bool keep_inside) {
  auto canonical = [](gp_Dir d) {
    bool neg = d.Z() < 0 || (d.Z() == 0 && (d.Y() < 0 || (d.Y() == 0 && d.X() < 0)));
    return neg ? d.Reversed() : d;
  };
  auto num = [](double x) {
    char buf[40];
    std::snprintf(buf, sizeof buf, "%.6f,", r6(x));
    return std::string(buf);
  };
  std::string k = keep_inside ? "1|" : "0|";
  BRepAdaptor_Surface ad(face);
  GeomAbs_SurfaceType kind = ad.GetType();
  if (kind == GeomAbs_Plane) {
    gp_Pln pl = ad.Plane();
    gp_Dir n = canonical(pl.Axis().Direction());
    return "plane" + num(n.X()) + num(n.Y()) + num(n.Z()) + num(gp_Vec(n).Dot(gp_Vec(pl.Location().XYZ()))) + k;
  }
  if (kind == GeomAbs_Cylinder) {
    gp_Cylinder c = ad.Cylinder();
    gp_Dir d = canonical(c.Axis().Direction());
    gp_Vec loc(c.Axis().Location().XYZ());
    gp_Vec foot = loc - gp_Vec(d).Multiplied(loc.Dot(gp_Vec(d)));
    return "cyl" + num(d.X()) + num(d.Y()) + num(d.Z()) + num(foot.X()) + num(foot.Y()) + num(foot.Z()) +
           num(c.Radius()) + k;
  }
  if (kind == GeomAbs_Sphere) {
    gp_Sphere sp = ad.Sphere();
    return "sph" + num(sp.Location().X()) + num(sp.Location().Y()) + num(sp.Location().Z()) + num(sp.Radius()) + k;
  }
  return {};
}

inline bool trim_misses(const TopoDS_Shape &tool, bool keep_inside, const TopoDS_Shape &trim) {
  Bnd_Box tb, trim_box;
  BRepBndLib::Add(tool, tb);
  BRepBndLib::Add(trim, trim_box);
  if (tb.IsVoid()) return true;
  if (!keep_inside) return tb.IsOut(trim_box);
  double x0, y0, z0, x1, y1, z1;
  tb.Get(x0, y0, z0, x1, y1, z1);
  for (double x : {x0, x1})
    for (double y : {y0, y1})
      for (double z : {z0, z1})
        if (BRepClass3d_SolidClassifier(trim, gp_Pnt(x, y, z), 1e-7).State() != TopAbs_IN) return false;
  return true;
}

// A face beside the edge rather than across it, like the shoulder a flat neck
// runs out of or a corner round the edge runs on into, has the edge on the
// wrong side of its surface, and keeping only its body's side would drop the
// whole blend.
inline bool trims_edge_away(const Trim &trim, const TopoDS_Edge &edge) {
  BRepAdaptor_Curve crv(edge);
  double t0 = crv.FirstParameter(), t1 = crv.LastParameter();
  BRepClass3d_SolidClassifier cls(trim.solid);
  for (double f : {0.02, 0.5, 0.98}) {
    cls.Perform(crv.Value(t0 + (t1 - t0) * f), 1e-7);
    TopAbs_State st = cls.State();
    if (trim.keep_inside ? st == TopAbs_OUT : st == TopAbs_IN) return true;
  }
  return false;
}

inline bool touches(const TopoDS_Shape &edge, const std::vector<TopoDS_Vertex> &vertices) {
  for (TopExp_Explorer ex(edge, TopAbs_VERTEX); ex.More(); ex.Next())
    for (const TopoDS_Vertex &v : vertices)
      if (ex.Current().IsSame(v)) return true;
  return false;
}

inline std::pair<bool, gp_Pnt> convex_between(const TopoDS_Face &own, const TopoDS_Face &g, const TopoDS_Edge &bound) {
  double tol = std::max(BRep_Tool::Tolerance(bound), 1e-6);
  Sides ab;
  ab.emplace_back(new Side(own, bound));
  ab.emplace_back(new Side(g, bound));
  BRepAdaptor_Curve crv(bound);
  double t = 0.5 * (crv.FirstParameter() + crv.LastParameter());
  gp_Pnt Pp;
  gp_Vec Vv;
  crv.D1(t, Pp, Vv);
  if (Vv.Magnitude() < 1e-12) throw err("the boundary has a cusp");
  gp_Vec T = Vv.Normalized();
  gp_Vec na = ab[0]->normal_on_edge(t), nb = ab[1]->normal_on_edge(t);
  if (std::abs(na.Dot(nb)) > 0.9998) return {false, Pp};
  return {convexity(Pp, T, ab, na, nb, tol) > 0, Pp};
}

inline std::vector<Trim> trims(const TopoDS_Shape &shape, const TopoDS_Edge &edge, const std::vector<TopoDS_Face> &faces,
                               int s, double size) {
  std::vector<TopoDS_Vertex> ends;
  for (TopExp_Explorer ex(edge, TopAbs_VERTEX); ex.More(); ex.Next()) ends.push_back(TopoDS::Vertex(ex.Current()));
  TopTools_IndexedDataMapOfShapeListOfShape emap;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, emap);
  std::vector<Trim> out;
  std::vector<Opt<std::string>> keys;
  std::vector<TopoDS_Face> seen(faces);
  auto seen_has = [&](const TopoDS_Shape &g) {
    for (const TopoDS_Face &x : seen)
      if (g.IsSame(x)) return true;
    return false;
  };
  auto add = [&](const TopoDS_Face &g, const Opt<Trim> &trim) {
    if (!trim || trims_edge_away(*trim, edge)) return;
    seen.push_back(g);
    auto key = surface_key(g, trim->keep_inside);
    if (key) {
      for (auto &k : keys)
        if (k && *k == *key) return;
    }
    keys.push_back(key);
    out.push_back(*trim);
  };
  for (const TopoDS_Face &own : faces) {
    for (TopExp_Explorer ee(own, TopAbs_EDGE); ee.More(); ee.Next()) {
      TopoDS_Edge bound = TopoDS::Edge(ee.Current());
      if (bound.IsSame(edge) || BRep_Tool::Degenerated(bound)) continue;
      if (s > 0 && !touches(bound, ends)) continue;
      int idx = emap.FindIndex(bound);
      if (!idx) continue;
      for (TopTools_ListOfShape::Iterator it(emap.FindFromIndex(idx)); it.More(); it.Next()) {
        TopoDS_Face g = TopoDS::Face(it.Value());
        if (seen_has(g)) continue;
        std::pair<bool, gp_Pnt> cv;
        try {
          cv = convex_between(own, g, bound);
        } catch (const SectionError &) {
          continue;
        }
        if (!cv.first) continue;
        add(g, trim_solid(g, cv.second, size));
      }
    }
  }
  if (s < 0) {
    TopTools_IndexedDataMapOfShapeListOfShape vmap;
    TopExp::MapShapesAndAncestors(shape, TopAbs_VERTEX, TopAbs_FACE, vmap);
    BRepAdaptor_Curve crv(edge);
    double mid = 0.5 * (crv.FirstParameter() + crv.LastParameter());
    for (const TopoDS_Vertex &v : ends) {
      int idx = vmap.FindIndex(v);
      if (!idx) continue;
      double t = BRep_Tool::Parameter(v, edge);
      gp_Pnt Pp;
      gp_Vec Vv;
      crv.D1(t, Pp, Vv);
      if (Vv.Magnitude() < 1e-12) continue;
      gp_Vec leaving = t > mid ? Vv.Normalized() : Vv.Normalized().Reversed();
      for (TopTools_ListOfShape::Iterator it(vmap.FindFromIndex(idx)); it.More(); it.Next()) {
        TopoDS_Face g = TopoDS::Face(it.Value());
        if (seen_has(g) || BRepAdaptor_Surface(g).GetType() != GeomAbs_Plane) continue;
        BRepGProp_Face props(g);
        double u0, u1, v0, v1;
        props.Bounds(u0, u1, v0, v1);
        gp_Pnt q;
        gp_Vec n;
        props.Normal(0.5 * (u0 + u1), 0.5 * (v0 + v1), q, n);
        if (n.Magnitude() < 1e-12 || leaving.Dot(n.Normalized()) < 1e-3) continue;
        add(g, trim_solid(g, Pp, size));
      }
    }
  }
  return out;
}

inline TopoDS_Shape outside_removed(const TopoDS_Shape &tool, const TopoDS_Shape &trim, double fuzz) {
  Bnd_Box box;
  BRepBndLib::Add(tool, box);
  box.Enlarge(1.0 + 0.1 * std::sqrt(box.SquareExtent()));
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  TopoDS_Shape around = BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
  for (double fz : {fuzz, 0.0}) {
    TopoDS_Shape got;
    try {
      TopoDS_Shape outside = boolean(Op::Cut, around, {trim}, fz);
      got = boolean(Op::Cut, tool, {outside}, fz);
    } catch (const SectionError &) {
      continue;
    }
    if (volume(got) > 1e-9 && BRepCheck_Analyzer(got).IsValid() && within(got, trim)) return got;
  }
  throw err("the blend could not be trimmed where its face ends");
}

inline std::vector<TopoDS_Shape> apply_trims(std::vector<TopoDS_Shape> tools, const std::vector<Trim> &trim_list,
                                             double fuzz) {
  for (const Trim &tr : trim_list) {
    std::vector<TopoDS_Shape> out;
    for (const TopoDS_Shape &t : tools) {
      if (trim_misses(t, tr.keep_inside, tr.solid)) {
        out.push_back(t);
        continue;
      }
      if (!tr.keep_inside) {
        TopoDS_Shape cut = boolean(Op::Cut, t, {tr.solid}, fuzz);
        if (volume(cut) > 1e-9) out.push_back(cut);
        continue;
      }
      Opt<TopoDS_Shape> kept;
      std::vector<std::tuple<TopoDS_Shape, TopoDS_Shape, double>> attempts = {
          std::make_tuple(t, tr.solid, fuzz), std::make_tuple(t, tr.solid, 0.0), std::make_tuple(tr.solid, t, fuzz)};
      for (int i = 0; i < 5 && !kept; ++i) {
        std::tuple<TopoDS_Shape, TopoDS_Shape, double> at;
        if (i < 3)
          at = attempts[i];
        else
          at = std::make_tuple(t, grown(tr.solid, i == 3 ? 1e-5 : 1e-4), fuzz);
        TopoDS_Shape got;
        try {
          got = boolean(Op::Common, std::get<0>(at), {std::get<1>(at)}, std::get<2>(at));
        } catch (const SectionError &) {
          continue;
        }
        if (volume(got) > 1e-9 && within(got, tr.solid)) kept = got;
      }
      if (!kept && inside_point(t, tr.solid)) kept = outside_removed(t, tr.solid, fuzz);
      if (kept) out.push_back(*kept);
    }
    tools = out;
  }
  return tools;
}

inline bool straight_meridian(const TopoDS_Face &f) {
  GeomAbs_SurfaceType kind = BRepAdaptor_Surface(f).GetType();
  return kind == GeomAbs_Plane || kind == GeomAbs_Cylinder || kind == GeomAbs_Cone;
}

// A torus or sphere on the axis is revolved too, for a fillet only, which is
// what an earlier rim fillet leaves next to a cup's rim.
inline Opt<gp_Ax1> common_axis(const BRepAdaptor_Curve &crv, const std::vector<TopoDS_Face> &faces, bool curved_ok) {
  if (crv.GetType() != GeomAbs_Circle) return {};
  gp_Ax1 ax = crv.Circle().Axis();
  auto on_axis = [&](const gp_Ax1 &other) {
    return other.IsParallel(ax, 1e-6) && gp_Lin(ax).Distance(other.Location()) < 1e-6;
  };
  for (const TopoDS_Face &f : faces) {
    BRepAdaptor_Surface ad(f);
    GeomAbs_SurfaceType kind = ad.GetType();
    if (kind == GeomAbs_Plane) {
      if (!ad.Plane().Axis().IsParallel(ax, 1e-6)) return {};
    } else if (kind == GeomAbs_Cylinder || kind == GeomAbs_Cone) {
      if (!on_axis(kind == GeomAbs_Cylinder ? ad.Cylinder().Axis() : ad.Cone().Axis())) return {};
    } else if (curved_ok && kind == GeomAbs_Torus) {
      if (!on_axis(ad.Torus().Axis())) return {};
    } else if (curved_ok && kind == GeomAbs_Sphere) {
      if (gp_Lin(ax).Distance(ad.Sphere().Location()) >= 1e-6) return {};
    } else {
      return {};
    }
  }
  return ax;
}

// --- one edge ----------------------------------------------------------------

// A contact of a convex round on its face, with the face's outward normal there.
struct Rest {
  gp_Pnt at;
  gp_Vec out;
};

// A convex round built though a contact runs past its face: `fits` is the
// share of the size up to which both contacts still rest on their faces.
struct Overrun {
  bool any = false;
  double fits = FITS_NONE;
  gp_Pnt at;
};

// A straight chamfer's contacts at one end of its edge, `into` running along the edge away from that end.
struct ChamferEnd {
  gp_Pnt at;
  gp_Vec into;
  gp_Pnt Q[2];
  TopoDS_Face faces[2];
};

// Across a flat face a G2 or G3 section ends with zero curvature, across any other it takes up the face's own.
inline bool flat_across(const TopoDS_Edge &edge, const TopoDS_Face &face, double size) {
  double k = face_curvature_across(edge, face);
  return k >= 0 && k * size < FLAT_ACROSS;
}

// The loft's V parameters follow chord length. Intersect each isocurve with the exact
// section plane instead of assuming that halfway along the edge means halfway in V.
inline bool matches_section(const Handle(Geom_Surface) &surf, const Contacts &c, int s, int cont, double size,
                            double profile, double fraction) {
  if (!c.rests) return false;
  std::vector<gp_Vec> ps = bent_poles(c, s, cont, profile);
  gp_Vec axis = c.normals[0].Crossed(c.normals[1]);
  if (axis.Magnitude() < 1e-8) return false;
  axis.Normalize();
  double u0, u1, v0, v1;
  surf->Bounds(u0, u1, v0, v1);
  double v = v0 + fraction * (v1 - v0);
  for (int i = 0; i <= 8; ++i) {
    double u = u0 + (u1 - u0) * i / 8;
    gp_Vec want = bezier_point(ps, i / 8.0);
    gp_Pnt p;
    gp_Vec du, dv;
    for (int it = 0; it < 9; ++it) {
      surf->D1(u, v, p, du, dv);
      double off = (V(p) - want).Dot(axis);
      if (std::abs(off) < 1e-10 * size) break;
      if (it == 8 || std::abs(dv.Dot(axis)) < 1e-12) return false;
      v -= off / dv.Dot(axis);
      if (!(v >= v0 && v <= v1)) return false;
    }
    if (!((V(p) - want).Magnitude() <= 1e-5 * size)) return false;
    if (i != 0 && i != 8) continue;
    int j = i == 0 ? 1 : 0;
    gp_Vec n = du.Crossed(dv);
    if (n.Magnitude() < 1e-12) return false;
    n.Normalize();
    if (n.Dot(c.normals[j]) < 0) n.Reverse();
    if (!(n.Angle(c.normals[j]) < 0.005 * M_PI / 180)) return false;
    gp_Vec tangent = axis.Crossed(n);
    if (tangent.Dot(V(c.K) - want) < 0) tangent.Reverse();
    Bend actual;
    if (!bend_at(surf, u, v, n, tangent.Normalized(), actual) ||
        std::abs(actual.k - c.bend[j].k) * size >= 1e-4 ||
        (cont >= 3 && std::abs(actual.rate - c.bend[j].rate) * size * size >= 1e-2))
      return false;
  }
  return true;
}

// A closed edge takes two lofts. Their common section can agree in position and still have a crease.
inline bool seam_matches(const Handle(Geom_Surface) &a, const Handle(Geom_Surface) &b, int cont, double size) {
  double u0, u1, v0, v1, x0, x1, y0, y1;
  a->Bounds(u0, u1, v0, v1);
  b->Bounds(x0, x1, y0, y1);
  for (int i = 0; i <= 8; ++i) {
    double u = u0 + (u1 - u0) * i / 8, x = x0 + (x1 - x0) * i / 8;
    gp_Pnt p, q;
    gp_Vec du, dv, dx, dy;
    a->D1(u, v1, p, du, dv);
    b->D1(x, y0, q, dx, dy);
    gp_Vec n = du.Crossed(dv), m = dx.Crossed(dy);
    if (n.Magnitude() < 1e-12 || m.Magnitude() < 1e-12 || !(p.Distance(q) <= 1e-5 * size)) return false;
    n.Normalize();
    m.Normalize();
    if (!(n.Angle(m) < 0.005 * M_PI / 180)) return false;
    Bend first, second;
    if (!bend_at(a, u, v1, n, n.Crossed(du).Normalized(), first) ||
        !bend_at(b, x, y0, m, m.Crossed(dx).Normalized(), second) ||
        std::abs(first.k - second.k) * size >= 1e-4 ||
        (cont >= 3 && std::abs(first.rate - second.rate) * size * size >= 1e-2))
      return false;
  }
  return true;
}

// The same section all along a straight edge: a plane, or a cylinder or an extrusion whose lines run along it.
inline bool runs_along(const TopoDS_Face &face, const gp_Dir &d) {
  BRepAdaptor_Surface ad(face);
  GeomAbs_SurfaceType kind = ad.GetType();
  if (kind == GeomAbs_Plane) return true;
  if (kind == GeomAbs_Cylinder) return ad.Cylinder().Axis().Direction().IsParallel(d, 1e-6);
  return kind == GeomAbs_SurfaceOfExtrusion && ad.Direction().IsParallel(d, 1e-6);
}

inline std::pair<int, std::vector<TopoDS_Shape>> edge_tool(const TopoDS_Shape &shape, const TopoDS_Edge &edge,
                                                           bool chamfer, double size, double size2, int cont,
                                                           double tol, bool draft, double profile, double margin,
                                                           std::vector<Rest> *rests = nullptr,
                                                           Overrun *over = nullptr, bool d1_second = false,
                                                           std::vector<ChamferEnd> *ends = nullptr) {
  std::vector<TopoDS_Face> faces = faces_of(shape, edge);
  if (d1_second) std::swap(faces[0], faces[1]);
  Sides sides;
  for (const TopoDS_Face &f : faces) sides.emplace_back(new Side(f, edge));
  if (cont >= 2 && !chamfer)
    for (auto &side : sides) side->curved = !flat_across(edge, side->face, size);
  const bool bent = sides[0]->curved || sides[1]->curved;
  BRepAdaptor_Curve crv(edge);
  double t0 = crv.FirstParameter(), t1 = crv.LastParameter();
  bool straight = crv.GetType() == GeomAbs_Line && sides[0]->planar && sides[1]->planar;
  bool closed = crv.Value(t0).Distance(crv.Value(t1)) < tol * 10;
  if (bent) {
    if (crv.GetType() == GeomAbs_Line) {
      gp_Dir d = crv.Line().Direction();
      straight = runs_along(faces[0], d) && runs_along(faces[1], d);
    }
    if (!straight && !(closed && common_axis(crv, faces, true)))
      for (auto &side : sides) {
        side->follow_centres = true;
        side->curved = !side->planar;
      }
  }

  struct Frame {
    gp_Pnt P;
    gp_Vec T, n1, n2;
    double parameter;
  };
  auto frame = [&](double t) {
    gp_Pnt Pp;
    gp_Vec Vv;
    crv.D1(t, Pp, Vv);
    if (Vv.Magnitude() < 1e-12) throw err("the edge has a cusp");
    return Frame{Pp, Vv.Normalized(), sides[0]->normal_on_edge(t), sides[1]->normal_on_edge(t), t};
  };

  const bool changing = bent && sides[0]->follow_centres;
  Frame fm = frame(0.5 * (t0 + t1));
  int s = convexity(fm.P, fm.T, sides, fm.n1, fm.n2, tol);
  // On a bounded spline both probes can project to the boundary. Its oriented edge still tells which side is in.
  if (changing) {
    for (TopExp_Explorer it(faces[0], TopAbs_EDGE); it.More(); it.Next()) {
      if (!edge.IsSame(it.Current())) continue;
      gp_Vec inward = fm.n1.Crossed(fm.T);
      if (it.Current().Orientation() == TopAbs_REVERSED) inward.Reverse();
      s = inward.Dot(fm.n2) < 0 ? 1 : -1;
      break;
    }
  }
  if (s > 0) margin = 1.0;
  // Where the faces turn tangent at an end, like the mitre two rounds leave where they meet, no ball fits and the
  // round shrinks to nothing: the sections stop short of that end and the loft closes on its point.
  double ta = t0, tb = t1;
  Opt<gp_Pnt> tips[2];
  if (!closed && !straight) {
    const double fade = std::cos(FADE_DEG * M_PI / 180);
    auto tangent = [&](double t) {
      Frame f = frame(t);
      return f.n1.Dot(f.n2) > fade;
    };
    if (!tangent(0.5 * (t0 + t1)))
      for (int k = 0; k < 2; ++k) {
        double end = k == 0 ? t0 : t1;
        if (!tangent(end)) continue;
        if (changing) throw err(changing_message(cont));
        double lo = 0.5 * (t0 + t1), hi = end;
        for (int i = 0; i < 40; ++i) {
          double m = 0.5 * (lo + hi);
          (tangent(m) ? hi : lo) = m;
        }
        (k == 0 ? ta : tb) = lo;
        tips[k] = crv.Value(end);
        for (auto &sd : sides) sd->follow_centres = true;
      }
  }
  sides[0]->normal_on_edge_cached = fm.n1;
  sides[1]->normal_on_edge_cached = fm.n2;
  if (!bent) face_limits(fm.P, fm.T, sides, s, chamfer, size, size2, cont);
  // A convex edge gets no face limits, so a G2 section whose longer setback
  // leaves the face would be lofted anyway and cut the body into a shape
  // nobody asked for, or keep the boolean busy for minutes.
  if (cont >= 2 && s > 0 && !chamfer && !bent) {
    Contacts c = contacts(fm.P, fm.T, sides, s, chamfer, size, size2, cont);
    for (int k = 0; k < 2; ++k)
      if (!sides[k]->contains(c.Q[k], std::max(tol * 10, 1e-5)))
        throw err(cont >= 3 ? "at this size the G3 blend runs off the face, it sets back 1.46 times the radius"
                            : "at this size the G2 blend runs off the face, it sets back 1.55 times the radius");
  }
  double reach = size * setback_of(cont) + (std::isnan(size2) ? 0.0 : size2);
  double fuzz = std::max(tol * 10, 1e-5);

  Opt<gp_Ax1> axis = closed ? common_axis(crv, faces, !chamfer) : Opt<gp_Ax1>();
  if (axis)
    for (auto &sd : sides) sd->planar = sd->planar || straight_meridian(sd->face);
  auto set_frame = [&](const Frame &f) {
    sides[0]->parameter = sides[1]->parameter = f.parameter;
    sides[0]->normal_on_edge_cached = f.n1;
    sides[1]->normal_on_edge_cached = f.n2;
    if (!chamfer) return;
    const gp_Vec ns[2] = {f.n1, f.n2};
    for (int k = 0; k < 2; ++k) {
      gp_Vec d = ns[k].Crossed(f.T);
      if (d.Magnitude() < 1e-12) throw err("the edge runs along a face normal");
      sides[k]->inward_cached = d.Normalized().Multiplied(sides[k]->inward_sign);
    }
  };
  std::vector<Frame> probes;
  if (changing)
    for (int k = 0; k < 9; ++k) probes.push_back(frame(ta + (tb - ta) * (k + 0.5) / 9));
  else if (closed)
    for (int k = 0; k < 8; ++k) probes.push_back(frame(t0 + (t1 - t0) * k / 8));
  else
    probes.push_back(fm);
  std::unique_ptr<BRepClass3d_SolidClassifier> body;
  const bool meridian[2] = {sides[0]->planar, sides[1]->planar};
  // Beside a face that bends the section has to end on both faces as it is: moved back to a face's end it would no
  // longer share the face's curvature there.
  auto bent_misfit = [&](const Frame &f, double sz) {
    set_frame(f);
    try {
      Contacts c = contacts(f.P, f.T, sides, s, false, sz, size2, cont);
      if (!c.rests) return Misfit::Curve;
      double r = sz * setback_of(cont);
      for (int j = 0; j < 2; ++j) {
        double u, v;
        if (!sides[j]->curved) continue;
        if (!sides[j]->uv_of(c.Q[j], u, v) ||
            tightest_at(sides[j]->surf, u, v, c.normals[j].Multiplied(-s)) * r >= 0.95)
          return Misfit::Curve;
      }
      for (int j = 0; j < 2; ++j)
        if (!sides[j]->contains(c.Q[j], fuzz)) return Misfit::Off;
      gp_Pnt Q[2] = {c.Q[0], c.Q[1]};
      if (axis && clamp_to_axis(Q, c.K, f.P, *axis)) return Misfit::Off;
      std::vector<gp_Vec> ps = bent_poles(c, s, cont, profile);
      // Note: no more than noise. A section that dips out of a face crosses it a second time beside the contact, and
      // the boolean then ends the round there, where the curvature does not match.
      const double out = 1e-9 * std::max(1.0, sz);
      std::vector<double> stations = {0.005, 0.01, 0.02, 0.98, 0.99, 0.995};
      for (int i = 1; i <= 24; ++i) stations.push_back(i / 25.0);
      for (double at : stations) {
        gp_Vec p = bezier_point(ps, at);
        for (int j = 0; j < 2; ++j) {
          auto foot = sides[j]->foot(P(p));
          double h = foot ? (p - V(foot->first)).Dot(foot->second) : (p - V(c.Q[j])).Dot(c.normals[j]);
          if (h * s > out) return Misfit::Curve;
        }
      }
    } catch (const SectionError &) {
      return Misfit::Curve;
    }
    return Misfit::None;
  };
  // A cut's ball may run on past a face along that face's surface, carving what
  // lies above it. Sunk in the body, a ball whose contact runs past a face's
  // end into material digs into another part (a boss rim into the plate under
  // it); one whose centre is out in the air is cutting the corner from outside,
  // a thin rim carved deeper, whatever its contact passes through. Unless it
  // still rests on the other face: then it is rounding the edge and digs the
  // same groove, its centre out only because the body is thinner than the ball
  // (a seat cone's post into the plate it stands on). A side taken as its
  // tangent plane is no rest, its contact lies off the surface however it
  // projects. A fill's is clamped to its faces instead (face_limits). A curved
  // meridian keeps its surface while the ball rests on the face, past it the
  // blend follows its tangent plane at the edge, like a flat face whose
  // contact runs past its end; on the far side of the tube the ball would land
  // in the wrong place. Resting on the face round part of the edge and past it
  // round the rest, no one revolved section is right.
  auto misfit = [&](double k) {
    double sz = size * k, sz2 = std::isnan(size2) ? size2 : size2 * k;
    for (int j = 0; j < 2; ++j) sides[j]->planar = meridian[j];
    if (bent) {
      for (const Frame &f : probes) {
        Misfit why = bent_misfit(f, sz);
        if (why != Misfit::None) return why;
      }
      return Misfit::None;
    }
    if (axis) {
      bool on[2] = {false, false}, off[2] = {false, false};
      for (const Frame &f : probes) {
        if (sides[0]->planar && sides[1]->planar) break;
        set_frame(f);
        Contacts c = contacts(f.P, f.T, sides, s, chamfer, sz, sz2, cont);
        for (int j = 0; j < 2; ++j)
          if (!sides[j]->planar) (sides[j]->contains(c.Q[j], fuzz) ? on : off)[j] = true;
      }
      for (int j = 0; j < 2; ++j) {
        if (!off[j]) continue;
        if (on[j]) return Misfit::Mixed;
        sides[j]->planar = true;
      }
    }
    if (s < 0) return Misfit::None;
    for (const Frame &f : probes) {
      set_frame(f);
      Contacts c = contacts(f.P, f.T, sides, s, chamfer, sz, sz2, cont);
      bool on[2];
      for (int j = 0; j < 2; ++j) on[j] = sides[j]->contains(c.Q[j], fuzz);
      if (on[0] && on[1]) continue;
      if (!body) body.reset(new BRepClass3d_SolidClassifier(shape));
      int held = on[0] ? 0 : on[1] ? 1 : -1;
      if (held < 0 || !sides[held]->contains(c.Q[held], fuzz, std::max(fuzz, 1e-4 * sz))) {
        gp_Pnt centre = c.C ? P(*c.C) : P((V(c.Q[0]) + V(c.Q[1])).Multiplied(0.5));
        body->Perform(centre, fuzz);
        if (body->State() != TopAbs_IN) continue;
      }
      for (int j = 0; j < 2; ++j) {
        if (on[j]) continue;
        body->Perform(c.Q[j], fuzz);
        if (body->State() == TopAbs_IN) return Misfit::IntoBody;
      }
    }
    return Misfit::None;
  };
  Misfit why = misfit(1.0);
  if (why != Misfit::None) {
    double lo = 0.0, hi = 1.0;
    if (misfit(1e-3) == Misfit::None) {
      lo = 1e-3;
      for (int i = 0; i < 30; ++i) {
        check_cancel();
        double mid = 0.5 * (lo + hi);
        (misfit(mid) == Misfit::None ? lo : hi) = mid;
      }
      why = misfit(hi);
    }
    throw TooLarge(why, lo > 0 ? lo : FITS_NONE, fm.P);
  }
  if (over && s > 0) {
    auto rests_both = [&](double k) {
      double sz2 = std::isnan(size2) ? size2 : size2 * k;
      for (const Frame &f : probes) {
        set_frame(f);
        Contacts c = contacts(f.P, f.T, sides, s, chamfer, size * k, sz2, cont);
        if (!sides[0]->contains(c.Q[0], fuzz) || !sides[1]->contains(c.Q[1], fuzz)) return false;
      }
      return true;
    };
    if (!rests_both(1.0)) {
      double lo = 0.0, hi = 1.0;
      if (rests_both(1e-3)) {
        lo = 1e-3;
        for (int i = 0; i < 30; ++i) {
          double mid = 0.5 * (lo + hi);
          (rests_both(mid) ? lo : hi) = mid;
        }
      }
      over->any = true;
      over->fits = lo > 0 ? lo : FITS_NONE;
      over->at = fm.P;
    }
  }
  // A neighbour that closes in on this edge may cross its round at an end only,
  // the middles still apart (the slanted sides of a trapezoid), so the ends rest too.
  if (rests && s > 0) {
    std::vector<Frame> at = closed ? probes : std::vector<Frame>{frame(ta), fm, frame(tb)};
    for (const Frame &f : at) {
      set_frame(f);
      Contacts c = contacts(f.P, f.T, sides, s, chamfer, size, size2, cont);
      for (int j = 0; j < 2; ++j) {
        if (!sides[j]->contains(c.Q[j], fuzz)) continue;
        gp_Vec out = c.normals[j];
        if (out.Magnitude() < 1e-12) continue;
        out.Normalize();
        if (out.Dot(V(c.Q[1 - j]) - V(c.Q[j])) > 0) out.Reverse();
        rests->push_back({c.Q[j], out});
      }
    }
  }
  set_frame(fm);

  if (axis) {
    Frame f0 = frame(t0);
    set_frame(f0);
    Section sec = section(f0.P, f0.T, sides, s, chamfer, size, size2, cont, profile, &*axis, margin);
    BRepBuilderAPI_MakeFace face(sec.wire, true);
    if (face.IsDone()) {
      BRepPrimAPI_MakeRevol rev(face.Face(), *axis);
      rev.Build();
      if (rev.IsDone()) {
        std::vector<TopoDS_Shape> tools = {rev.Shape()};
        return {s, apply_trims(tools, trims(shape, edge, faces, s, 50 * reach + 10), fuzz)};
      }
    }
    if (bent) throw err("the blend sections would not loft");
  }

  // A tilted section through the last vertex can stop inside the body. Run past it before trimming.
  if (changing && !closed) {
    gp_Pnt pt;
    gp_Vec speed;
    crv.D1(t0, pt, speed);
    ta -= reach / speed.Magnitude();
    crv.D1(t1, pt, speed);
    tb += reach / speed.Magnitude();
    for (double t : {ta, tb}) {
      Frame f = frame(t);
      set_frame(f);
      Contacts c = contacts(f.P, f.T, sides, s, false, size, size2, cont);
      for (int j = 0; j < 2; ++j)
        if (sides[j]->contains(c.Q[j], fuzz, fuzz)) throw err(changing_message(cont));
    }
  }
  // Refining isolated intervals changes the chord length fit in their neighbors too.
  for (int n = closed ? 48 : 24; n <= 96; n *= 2) {
    std::vector<double> ts;
    if (straight) {
      ts = {t0, t1};
    } else {
      for (int k = 0; k <= n; ++k) ts.push_back(ta + (tb - ta) * k / n);
    }
    std::vector<TopoDS_Wire> wires;
    bool have_prev = false;
    gp_Vec prev_inner, prev_T;
    gp_Pnt prev_P;
    for (double t : ts) {
      check_cancel();
      Frame f = frame(t);
      set_frame(f);
      Section sec = section(f.P, f.T, sides, s, chamfer, size, size2, cont, profile, nullptr, margin);
      if (wires.empty() && !tips[0] && !cappable(sec.wire)) throw err("the blend sections would not close into a solid");
      if (ends && chamfer && straight && s > 0) {
        Contacts c = contacts(f.P, f.T, sides, s, chamfer, size, size2, cont);
        ends->push_back({f.P, t == ta ? f.T : f.T.Reversed(), {c.Q[0], c.Q[1]}, {faces[0], faces[1]}});
      }
      if (have_prev && (sec.inner - prev_inner).Dot(prev_T) <= 1e-3 * f.P.Distance(prev_P))
        throw err("at this size the blend is tighter than the edge's own curve");
      have_prev = true;
      prev_inner = sec.inner;
      prev_T = f.T;
      prev_P = f.P;
      wires.push_back(sec.wire);
    }

    bool refine = false;
    std::vector<Handle(Geom_Surface)> strips;
    auto loft = [&](const std::vector<TopoDS_Wire> &ws, size_t start = 0) {
      BRepOffsetAPI_ThruSections mk(true, ws.size() == 2, changing ? 1e-8 : LOFT_PLANE_TOL);
      mk.CheckCompatibility(false);
      if (tips[0]) mk.AddVertex(BRepBuilderAPI_MakeVertex(*tips[0]).Vertex());
      for (const TopoDS_Wire &w : ws) mk.AddWire(w);
      if (tips[1]) mk.AddVertex(BRepBuilderAPI_MakeVertex(*tips[1]).Vertex());
      check_cancel();
      mk.Build();
      if (!mk.IsDone()) throw err("the blend sections would not loft");
      if (!closed_solid(mk.Shape())) throw err("the blend sections would not close into a solid");
      if (changing) {
        TopoDS_Shape strip;
        for (TopExp_Explorer it(ws.front(), TopAbs_EDGE); it.More(); it.Next()) {
          auto arc = TopoDS::Edge(it.Current());
          if (BRepAdaptor_Curve(arc).GetType() == GeomAbs_BezierCurve) strip = mk.GeneratedFace(arc);
        }
        if (strip.IsNull()) throw err(changing_message(cont));
        auto surf = BRep_Tool::Surface(TopoDS::Face(strip));
        strips.push_back(surf);
        size_t count = ws.size() - 1;
        for (size_t j = 0; j < count; ++j) {
          check_cancel();
          double t = (ts[start + j] + ts[start + j + 1]) / 2;
          Frame f = frame(t);
          set_frame(f);
          Contacts c = contacts(f.P, f.T, sides, s, false, size, size2, cont);
          if (!matches_section(surf, c, s, cont, size, profile, (j + 0.5) / count)) {
            refine = true;
            break;
          }
        }
      }
      return mk.Shape();
    };
    auto slice = [](const std::vector<TopoDS_Wire> &ws, size_t a, size_t b) {
      return std::vector<TopoDS_Wire>(ws.begin() + a, ws.begin() + b);
    };

    std::vector<TopoDS_Shape> tools;
    size_t half = wires.size() / 2;
    if (!changing && draft && wires.size() > 4) {
      one_shot_memo().thinned = true;
      std::vector<size_t> keep;
      for (size_t k = 0; k < wires.size(); k += 3) keep.push_back(k);
      if (keep.back() != wires.size() - 1) keep.push_back(wires.size() - 1);
      if (closed && std::find(keep.begin(), keep.end(), half) == keep.end()) {
        keep.push_back(half);
        std::sort(keep.begin(), keep.end());
      }
      size_t mid = closed ? static_cast<size_t>(std::find(keep.begin(), keep.end(), half) - keep.begin()) : 0;
      std::vector<TopoDS_Wire> kept;
      for (size_t k : keep) kept.push_back(wires[k]);
      if (closed)
        tools = {loft(slice(kept, 0, mid + 1)), loft(slice(kept, mid, kept.size()))};
      else
        tools = {loft(kept)};
    } else if (closed) {
      tools = {loft(slice(wires, 0, half + 1)), loft(slice(wires, half, wires.size()), half)};
    } else {
      tools = {loft(wires)};
    }
    if (changing && closed && !refine)
      refine = !seam_matches(strips[0], strips[1], cont, size) || !seam_matches(strips[1], strips[0], cont, size);
    if (refine) continue;
    return {s, apply_trims(tools, trims(shape, edge, faces, s, 50 * reach + 10), fuzz)};
  }
  throw err(changing_message(cont));
}

// --- corners -----------------------------------------------------------------

inline std::pair<std::vector<gp_Vec>, std::vector<double>> section_poles(const gp_Vec &Qa, const gp_Vec &K,
                                                                         const gp_Vec &Qb, int cont, double k,
                                                                         double profile) {
  if (cont >= 3) {
    std::vector<gp_Vec> ps = g3_poles(Qa, K, Qb, profile);
    return {ps, std::vector<double>(ps.size(), 1.0)};
  }
  if (cont == 2 && std::abs(profile) < 1e-12) {
    double t = 1 - G2_TENSION;
    return {{Qa, Qa + (K - Qa).Multiplied(t), K, Qb + (K - Qb).Multiplied(t), Qb}, {1.0, 1.0, 1.0, 1.0, 1.0}};
  }
  if (cont == 2) {
    std::vector<gp_Vec> ps = g2_poles(Qa, K, Qb, profile);
    return {ps, std::vector<double>(ps.size(), 1.0)};
  }
  return {{Qa, K, Qb}, {1.0, std::sin(M_PI / 4) * k, 1.0}};
}

inline TopoDS_Shape patch_solid(const gp_Vec &A, const std::vector<gp_Vec> &ns, double d, int cont, double k,
                                double profile) {
  gp_Vec a = A, n1 = ns[0], n2 = ns[1], n3 = ns[2];
  gp_Vec up = n3.Multiplied(d);
  gp_Vec pole = a + up;
  auto ring =
      section_poles(a + n1.Multiplied(d), a + n1.Multiplied(d) + n2.Multiplied(d), a + n2.Multiplied(d), cont, k, profile);
  std::vector<std::pair<std::vector<gp_Vec>, std::vector<double>>> rows;
  for (const gp_Vec &e : ring.first) rows.push_back(section_poles(pole, e + up, e, cont, k, profile));
  int nu = static_cast<int>(ring.first.size()), nv = static_cast<int>(rows[0].first.size());
  TColgp_Array2OfPnt poles(1, nu, 1, nv);
  TColStd_Array2OfReal weights(1, nu, 1, nv);
  for (int i = 0; i < nu; ++i)
    for (int j = 0; j < nv; ++j) {
      poles.SetValue(i + 1, j + 1, P(rows[i].first[j]));
      weights.SetValue(i + 1, j + 1, ring.second[i] * rows[i].second[j]);
    }
  Handle(Geom_BezierSurface) surf = new Geom_BezierSurface(poles, weights);
  std::vector<TopoDS_Face> faces = {BRepBuilderAPI_MakeFace(surf, 0.0, 1.0, 0.0, 1.0, 1e-7).Face()};
  struct IsoEnd {
    Handle(Geom_Curve) crv;
    gp_Vec e0, e1;
  };
  std::vector<IsoEnd> isos = {{surf->UIso(0.0), a + n1.Multiplied(d), pole},
                              {surf->UIso(1.0), a + n2.Multiplied(d), pole},
                              {surf->VIso(1.0), a + n1.Multiplied(d), a + n2.Multiplied(d)}};
  for (auto &iso : isos) {
    BRepBuilderAPI_MakeWire wire;
    wire.Add(BRepBuilderAPI_MakeEdge(iso.crv).Edge());
    BRepBuilderAPI_MakePolygon cornerp(P(iso.e1), P(a), P(iso.e0));
    wire.Add(cornerp.Wire());
    if (!wire.IsDone()) throw err("the corner patch did not close");
    BRepBuilderAPI_MakeFace face(wire.Wire(), true);
    if (!face.IsDone()) throw err("the corner patch did not close");
    faces.push_back(face.Face());
  }
  BRepBuilderAPI_Sewing sew(1e-6);
  for (const TopoDS_Face &f : faces) sew.Add(f);
  sew.Perform();
  TopExp_Explorer shell(sew.SewedShape(), TopAbs_SHELL);
  if (!shell.More()) throw err("the corner patch did not close");
  ShapeFix_Solid fix;
  TopoDS_Solid solid = fix.SolidFromShell(TopoDS::Shell(shell.Current()));
  if (!BRepCheck_Analyzer(solid).IsValid() || !sane_volume(solid)) throw err("the corner patch did not close");
  return solid;
}

inline Opt<std::pair<gp_Pnt, gp_Vec>> surface_normal(const TopoDS_Face &face,
                                                                const Handle(Geom_Surface) & surf, const gp_Pnt &pnt) {
  GeomAPI_ProjectPointOnSurf proj(pnt, surf);
  if (proj.NbPoints() == 0) return {};
  double u, v;
  proj.LowerDistanceParameters(u, v);
  gp_Pnt p;
  gp_Vec n;
  BRepGProp_Face(face).Normal(u, v, p, n);
  if (n.Magnitude() < 1e-12) return {};
  return std::make_pair(proj.NearestPoint(), n.Normalized());
}

inline Opt<std::pair<gp_Vec, std::vector<gp_Vec>>> corner_ball(const std::vector<TopoDS_Face> &faces,
                                                                         const gp_Pnt &Vt, double r) {
  std::vector<gp_Pnt> feet;
  std::vector<gp_Vec> ns;
  std::vector<Handle(Geom_Surface)> surfs;
  for (const TopoDS_Face &f : faces) {
    Handle(Geom_Surface) surf = BRep_Tool::Surface(f);
    auto got = surface_normal(f, surf, Vt);
    if (!got) return {};
    feet.push_back(Vt);
    ns.push_back(got->second);
    surfs.push_back(surf);
  }
  Opt<gp_Vec> C;
  for (int it = 0; it < 8; ++it) {
    double rows[3][3], rhs[3];
    for (int i = 0; i < 3; ++i) {
      rows[i][0] = ns[i].X();
      rows[i][1] = ns[i].Y();
      rows[i][2] = ns[i].Z();
      rhs[i] = ns[i].Dot(V(feet[i])) - r;
    }
    C = solve3(rows, rhs);
    if (!C) return {};
    double moved = 0.0;
    for (size_t k = 0; k < faces.size(); ++k) {
      auto got = surface_normal(faces[k], surfs[k], P(*C));
      if (!got) return {};
      gp_Vec n = got->second;
      if (n.Dot(ns[k]) < 0) n.Reverse();
      moved = std::max(moved, got->first.Distance(feet[k]));
      feet[k] = got->first;
      ns[k] = n;
    }
    if (moved < 1e-9) break;
  }
  return std::make_pair(*C, ns);
}

inline std::vector<TopoDS_Shape> unique(const TopTools_ListOfShape &shapes, bool degenerate_ok = true) {
  std::vector<TopoDS_Shape> out;
  for (TopTools_ListOfShape::Iterator it(shapes); it.More(); it.Next()) {
    const TopoDS_Shape &s = it.Value();
    if (!degenerate_ok && s.ShapeType() == TopAbs_EDGE && BRep_Tool::Degenerated(TopoDS::Edge(s))) continue;
    bool seen = false;
    for (const TopoDS_Shape &x : out) seen = seen || s.IsSame(x);
    if (!seen) out.push_back(s);
  }
  return out;
}

// The corners of the last section build where G2 or G3 rounds beside a curved face cross without a patch.
struct Creases {
  int n = 0;
  gp_Pnt at;
};

inline Creases &last_creases() {
  static thread_local Creases c;
  return c;
}

inline std::vector<TopoDS_Shape> ball_corners(const TopoDS_Shape &shape,
                                              const std::vector<std::pair<TopoDS_Shape, double>> &blended, int cont,
                                              double profile) {
  if (blended.size() < 3) return {};
  double weight = conic_weight_scale(profile);
  bool is_ball = cont < 2 && std::abs(weight - 1.0) < 1e-9;
  TopTools_IndexedDataMapOfShapeListOfShape vmap, fmap;
  TopExp::MapShapesAndAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, vmap);
  TopExp::MapShapesAndAncestors(shape, TopAbs_VERTEX, TopAbs_FACE, fmap);
  std::vector<TopoDS_Shape> out, done;
  for (const auto &er : blended) {
    check_cancel();
    double r = er.second;
    for (TopExp_Explorer ex(er.first, TopAbs_VERTEX); ex.More(); ex.Next()) {
      TopoDS_Vertex v = TopoDS::Vertex(ex.Current());
      bool was = false;
      for (const TopoDS_Shape &d : done) was = was || v.IsSame(d);
      if (was) continue;
      done.push_back(v);
      std::vector<TopoDS_Shape> around = unique(vmap.FindFromIndex(vmap.FindIndex(v)), false);
      std::vector<double> radii;
      for (const TopoDS_Shape &a : around) {
        bool hit = false;
        for (const auto &b : blended)
          if (b.first.IsSame(a)) {
            radii.push_back(b.second);
            hit = true;
            break;
          }
        if (!hit) break;
      }
      if (around.size() != 3 || radii.size() != 3 ||
          *std::max_element(radii.begin(), radii.end()) - *std::min_element(radii.begin(), radii.end()) > 1e-9)
        continue;
      std::vector<TopoDS_Face> faces;
      for (const TopoDS_Shape &f : unique(fmap.FindFromIndex(fmap.FindIndex(v)))) faces.push_back(TopoDS::Face(f));
      if (faces.size() != 3) continue;
      double setback = r * setback_of(cont);
      bool planes = true;
      for (const TopoDS_Face &f : faces) planes = planes && BRepAdaptor_Surface(f).GetType() == GeomAbs_Plane;
      if (!planes) {
        if (cont < 2) continue;
        bool bends = false;
        for (const TopoDS_Shape &a : around)
          for (const TopoDS_Face &f : faces_of(shape, a)) bends = bends || !flat_across(TopoDS::Edge(a), f, r);
        if (bends) {
          Creases &c = last_creases();
          if (c.n++ == 0) c.at = BRep_Tool::Pnt(v);
        }
        continue;
      }
      auto got = corner_ball(faces, BRep_Tool::Pnt(v), setback);
      if (!got) continue;
      gp_Vec C = got->first;
      std::vector<gp_Vec> &ns = got->second;
      if (!is_ball && (std::abs(ns[0].Dot(ns[1])) > 1e-6 || std::abs(ns[1].Dot(ns[2])) > 1e-6 ||
                       std::abs(ns[0].Dot(ns[2])) > 1e-6))
        continue;
      std::vector<gp_Vec> cols;
      for (int k = 0; k < 3; ++k) {
        gp_Vec d = ns[(k + 1) % 3].Crossed(ns[(k + 2) % 3]);
        double along = d.Dot(ns[k]);
        if (std::abs(along) < 1e-9) break;
        cols.push_back(d.Multiplied((setback * 1.02 + 1e-3) / along));
      }
      if (cols.size() != 3) continue;
      gp_Mat m(cols[0].XYZ(), cols[1].XYZ(), cols[2].XYZ());
      gp_GTrsf g(m, gp_XYZ(C.X(), C.Y(), C.Z()));
      TopoDS_Shape cell = BRepBuilderAPI_GTransform(BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape(), g, true).Shape();
      TopoDS_Shape cornerv;
      try {
        TopoDS_Shape kept = is_ball ? BRepPrimAPI_MakeSphere(P(C), r).Shape() : patch_solid(C, ns, setback, cont, weight, profile);
        cornerv = boolean(Op::Cut, cell, {kept}, 1e-6);
      } catch (const SectionError &) {
        continue;
      }
      if (BRepCheck_Analyzer(cornerv).IsValid() && sane_volume(cornerv)) out.push_back(cornerv);
    }
  }
  return out;
}

// --- the whole feature ---------------------------------------------------------

inline bool swallowed(const TopoDS_Shape &base, const std::vector<TopoDS_Shape> &tools) {
  NearTools nearby(tools);
  auto covered = [&](const gp_Pnt &p) { return nearby.hit(p, [](TopAbs_State st) { return st == TopAbs_IN; }); };
  int n = 0;
  bool bare = false;
  points_inside(base, true, [&](const gp_Pnt &p) {
    if (!covered(p)) {
      bare = true;
      return false;
    }
    n += 1;
    return n < 24;
  });
  if (bare) return false;
  Bnd_Box box;
  BRepBndLib::Add(base, box);
  if (box.IsVoid()) return n > 0;
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  BRepClass3d_SolidClassifier bc(base);
  const int k = 6;
  for (int i = 1; i < k; ++i)
    for (int j = 1; j < k; ++j)
      for (int m = 1; m < k; ++m) {
        gp_Pnt p(x0 + (x1 - x0) * i / k, y0 + (y1 - y0) * j / k, z0 + (z1 - z0) * m / k);
        bc.Perform(p, 1e-9);
        if (bc.State() != TopAbs_IN) continue;
        if (!covered(p)) return false;
        n += 1;
      }
  return n > 0;
}

// Thinner than this, what a cut leaves of the body is a membrane, not a part:
// boolean_one's last retry fuses the blend's own booleans at 1e-2, and a later
// cut through such a wall with the model's fuzz found nothing to remove.
const double MIN_SECTION = 1e-2;

// The faces of `out` a cut made, the ones lying inside `base`.
inline std::vector<TopoDS_Face> faces_cut_into(const TopoDS_Shape &base, const TopoDS_Shape &out,
                                               const std::vector<TopoDS_Shape> &tools) {
  std::vector<Bnd_Box> reach;
  for (const TopoDS_Shape &t : tools) {
    Bnd_Box box;
    BRepBndLib::Add(t, box);
    if (!box.IsVoid()) reach.push_back(box);
  }
  TopTools_IndexedMapOfShape old;
  TopExp::MapShapes(base, TopAbs_FACE, old);
  std::unique_ptr<BRepClass3d_SolidClassifier> bc;
  const double uv[5][2] = {{0.5, 0.5}, {0.3, 0.7}, {0.7, 0.3}, {0.25, 0.25}, {0.75, 0.75}};
  std::vector<TopoDS_Face> made;
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(out, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    TopoDS_Face f = TopoDS::Face(faces(i));
    if (old.Contains(f)) continue;
    Bnd_Box fb;
    BRepBndLib::Add(f, fb);
    bool reached = false;
    for (const Bnd_Box &b : reach) reached = reached || !fb.IsOut(b);
    if (!reached) continue;
    double u0, u1, v0, v1;
    BRepTools::UVBounds(f, u0, u1, v0, v1);
    BRepAdaptor_Surface surf(f);
    for (auto &q : uv) {
      gp_Pnt2d at(u0 + (u1 - u0) * q[0], v0 + (v1 - v0) * q[1]);
      if (BRepClass_FaceClassifier(f, at, 1e-9).State() != TopAbs_IN) continue;
      if (!bc) bc.reset(new BRepClass3d_SolidClassifier(base));
      bc->Perform(surf.Value(at.X(), at.Y()), 1e-7);
      if (bc->State() == TopAbs_IN) made.push_back(f);
      break;
    }
  }
  return made;
}

// Whether a face the cut made comes closer than `least` to a part of the body
// it does not touch, through material. A section cut down to that is two
// pieces held by a membrane. Faces are first sifted on a coarse mesh of a copy,
// and an edge is measured on its own only where every face it bounds touches
// the cut face, like the neck's far corner.
inline bool thin_section(const TopoDS_Shape &base, const TopoDS_Shape &out, const std::vector<TopoDS_Shape> &tools,
                         double least) {
  std::vector<TopoDS_Face> made = faces_cut_into(base, out, tools);
  if (made.empty()) return false;
  Bnd_Box whole;
  BRepBndLib::Add(out, whole);
  double defl = std::max(least, 1e-3 * std::sqrt(whole.SquareExtent()));
  std::vector<Bnd_Box> around;
  for (const TopoDS_Face &f : made) {
    Bnd_Box fb;
    BRepBndLib::Add(f, fb);
    fb.Enlarge(least);
    around.push_back(fb);
  }
  TopTools_IndexedMapOfShape all_faces, faces;
  TopExp::MapShapes(out, TopAbs_FACE, all_faces);
  TopoDS_Compound nearby;
  BRep_Builder builder;
  builder.MakeCompound(nearby);
  for (int i = 1; i <= all_faces.Extent(); ++i) {
    Bnd_Box gb;
    BRepBndLib::Add(all_faces(i), gb);
    bool reached = false;
    for (const Bnd_Box &b : around) reached = reached || (!gb.IsVoid() && !b.IsOut(gb));
    if (!reached) continue;
    faces.Add(all_faces(i));
    builder.Add(nearby, all_faces(i));
  }
  // Only the faces near the cut are meshed, on a copy, so the body keeps no mesh.
  BRepBuilderAPI_Copy meshed(nearby, false);
  BRepMesh_IncrementalMesh(meshed.Shape(), defl, false, 0.5, true);
  auto has_mesh = [](const TopoDS_Shape &f) {
    TopLoc_Location loc;
    return !BRep_Tool::Triangulation(TopoDS::Face(f), loc).IsNull();
  };
  TopTools_IndexedDataMapOfShapeListOfShape edge_faces;
  TopExp::MapShapesAndAncestors(out, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  std::vector<std::pair<TopoDS_Shape, TopoDS_Shape>> pairs;
  for (const TopoDS_Face &f : made) {
    TopTools_IndexedMapOfShape own;
    TopExp::MapShapes(f, TopAbs_VERTEX, own);
    auto touches = [&](const TopoDS_Shape &g) {
      for (TopExp_Explorer ex(g, TopAbs_VERTEX); ex.More(); ex.Next())
        if (own.Contains(ex.Current())) return true;
      return false;
    };
    Bnd_Box fb;
    BRepBndLib::Add(f, fb);
    fb.Enlarge(least);
    auto reaches = [&](const TopoDS_Shape &g) {
      Bnd_Box gb;
      BRepBndLib::Add(g, gb);
      return !gb.IsVoid() && !fb.IsOut(gb);
    };
    TopoDS_Shape fm = meshed.ModifiedShape(f);
    TopoDS_Compound sifted;
    builder.MakeCompound(sifted);
    TopTools_DataMapOfShapeShape original;
    for (int i = 1; i <= faces.Extent(); ++i) {
      const TopoDS_Shape &g = faces(i);
      if (g.IsSame(f) || !reaches(g) || touches(g)) continue;
      TopoDS_Shape gm = meshed.ModifiedShape(g);
      if (!has_mesh(fm) || !has_mesh(gm)) {
        pairs.push_back({f, g});
        continue;
      }
      builder.Add(sifted, gm);
      original.Bind(gm, g);
    }
    if (!original.IsEmpty()) {
      BRepExtrema_ShapeProximity prox(least + 2 * defl);
      prox.LoadShape1(fm);
      prox.LoadShape2(sifted);
      prox.Perform();
      if (!prox.IsDone()) {
        for (TopTools_DataMapOfShapeShape::Iterator it(original); it.More(); it.Next())
          pairs.push_back({f, it.Value()});
      } else {
        for (BRepExtrema_MapOfIntegerPackedMapOfInteger::Iterator it(prox.OverlapSubShapes2()); it.More(); it.Next()) {
          const TopoDS_Shape &gm = prox.GetSubShape2(it.Key());
          if (original.IsBound(gm)) pairs.push_back({f, original.Find(gm)});
        }
      }
    }
    for (int i = 1; i <= edge_faces.Extent(); ++i) {
      const TopoDS_Shape &e = edge_faces.FindKey(i);
      if (BRep_Tool::Degenerated(TopoDS::Edge(e)) || !reaches(e) || touches(e)) continue;
      bool hidden = true;
      for (TopTools_ListOfShape::Iterator it(edge_faces(i)); it.More() && hidden; it.Next())
        hidden = it.Value().IsSame(f) || touches(it.Value());
      if (hidden) pairs.push_back({f, e});
    }
  }
  std::vector<std::vector<std::pair<gp_Pnt, gp_Pnt>>> closest(pairs.size());
  OSD_Parallel::For(0, static_cast<int>(pairs.size()), [&](int i) {
    BRepExtrema_DistShapeShape d;
    d.SetFlag(Extrema_ExtFlag_MIN);
    d.LoadS1(pairs[i].first);
    d.LoadS2(pairs[i].second);
    d.Perform();
    if (!d.IsDone() || d.Value() >= least) return;
    for (int k = 1; k <= d.NbSolution(); ++k) closest[i].push_back({d.PointOnShape1(k), d.PointOnShape2(k)});
  });
  std::unique_ptr<BRepClass3d_SolidClassifier> oc;
  for (const auto &found : closest)
    for (const auto &ab : found) {
      double gap = ab.first.Distance(ab.second);
      if (gap < 1e-7) continue;
      if (!oc) oc.reset(new BRepClass3d_SolidClassifier(out));
      oc->Perform(P((V(ab.first) + V(ab.second)).Multiplied(0.5)), 0.1 * gap);
      if (oc->State() == TopAbs_IN) return true;
    }
  return false;
}

// While a search looks for the size that holds together, a build stops at
// the first boolean's pieces, and only the few full builds near it pay for
// the checks after it.
inline bool &pieces_only() {
  static thread_local bool on = false;
  return on;
}

// The fit search judges only overlaps and splits, so a corner it cannot mitre does not fail its sizes.
inline bool &sizing() {
  static thread_local bool on = false;
  return on;
}

// Whether the fit search let a corner pass that a real build refuses, since the last reset on this thread.
inline bool &lenient() {
  static thread_local bool on = false;
  return on;
}

struct Sizing {
  bool was = sizing();
  Sizing() { sizing() = true; }
  ~Sizing() { sizing() = was; }
};

inline TopoDS_Shape combine(const TopoDS_Shape &shape, const std::vector<TopoDS_Shape> &cut,
                            const std::vector<TopoDS_Shape> &fuse, double tol, bool one_shot) {
  double fuzz = std::max(tol * 10, 1e-5);
  if (!cut.empty() && swallowed(shape, cut)) throw err("at this size the blend removes the whole body");
  TopoDS_Shape out = shape;
  if (pieces_only()) {
    if (!cut.empty()) out = boolean(Op::Cut, out, cut, fuzz);
    if (!fuse.empty()) out = boolean(Op::Fuse, out, fuse, fuzz);
    if (solid_count(out) == 0) throw err("at this size the blend removes the whole body");
    if (solid_count(out) > solid_count(shape)) throw TooLarge(Misfit::Split, FITS_UNKNOWN, gp_Pnt());
    return out;
  }
  if (!cut.empty()) out = boolean_all(Op::Cut, out, cut, fuzz, one_shot);
  if (!fuse.empty()) out = boolean_all(Op::Fuse, out, fuse, fuzz, one_shot);
  check_cancel();
  try {
    ShapeUpgrade_UnifySameDomain up(copy(out), true, true, false);
    up.Build();
    TopoDS_Shape tidy = up.Shape();
    if (solid_count(tidy) == solid_count(out) &&
        (valid_shape(tidy) || !valid_shape(out)))
      out = tidy;
  } catch (...) {
  }
  if (solid_count(out) == 0) throw err("at this size the blend removes the whole body");
  if (solid_count(out) > solid_count(shape) || (!cut.empty() && thin_section(shape, out, cut, MIN_SECTION)))
    throw TooLarge(Misfit::Split, FITS_UNKNOWN, gp_Pnt());
  std::vector<TopoDS_Shape> all(cut);
  all.insert(all.end(), fuse.begin(), fuse.end());
  if (!sound(out, &shape) || !(kept_base(shape, out, all, false) || kept_base(shape, out, all)))
    throw err("at this size the blend makes a body that is not a valid solid");
  return out;
}

// The chosen edges, by index, that the last refusal on this thread was down to: the two whose rounds run into each
// other, or the one whose tool could not be built. Empty when no one edge is to blame.
inline std::vector<size_t> &blamed() {
  thread_local std::vector<size_t> b;
  return b;
}

// Each round's tool only asks whether its own contacts stay on its two faces.
// Two rounds on one face that reach past each other's contact lines each fit
// alone, and cut together they carve that face away into a shape nobody asked
// for (a box's end faces into pointed arches). Rounds whose edges meet at a
// vertex are left out: their tools cross at the corner by design, the corner
// blend fills it.
struct Round {
  size_t k = 0;
  TopoDS_Edge edge;
  gp_Pnt mid;
  double size = 0;
  std::vector<Rest> rests;
  std::vector<TopoDS_Shape> tools;
};

inline bool share_vertex(const TopoDS_Edge &a, const TopoDS_Edge &b) {
  TopTools_IndexedMapOfShape va, vb;
  TopExp::MapShapes(a, TopAbs_VERTEX, va);
  TopExp::MapShapes(b, TopAbs_VERTEX, vb);
  for (int i = 1; i <= va.Extent(); ++i)
    for (int j = 1; j <= vb.Extent(); ++j)
      if (va(i).IsSame(vb(j))) return true;
  return false;
}

// A round's tool meets its face tangent at its contact, so a contact a hair
// past it sits inside only by d^2 / 2r, below any classifier tolerance. Each
// contact is tested lifted into the band every tool keeps above its faces
// (`section`'s margin), where it is inside as deep as it lies past.
inline void rounds_keep_their_rests(const std::vector<Round> &rounds, double tol) {
  double slack = 10 * std::max(tol * 10, 1e-5);
  double band = INFINITY;
  for (const Round &r : rounds) band = std::min(band, std::max(0.02 * r.size, 0.01));
  for (const Round &cutter : rounds) {
    for (const TopoDS_Shape &t : cutter.tools) {
      Bnd_Box box;
      BRepBndLib::Add(t, box);
      std::unique_ptr<BRepClass3d_SolidClassifier> inside;
      for (const Round &r : rounds) {
        if (&r == &cutter || share_vertex(r.edge, cutter.edge)) continue;
        for (const Rest &rest : r.rests) {
          gp_Pnt p = P(V(rest.at) + rest.out.Multiplied(0.5 * band));
          if (box.IsOut(p)) continue;
          if (!inside) inside.reset(new BRepClass3d_SolidClassifier(t));
          inside->Perform(p, slack);
          if (inside->State() == TopAbs_IN) {
            blamed() = {cutter.k, r.k};
            throw TooLarge(Misfit::Overlap, FITS_UNKNOWN, r.mid);
          }
        }
      }
    }
  }
}

// The first round of the last build on this thread that runs past a face.
inline Overrun &last_overrun() {
  thread_local Overrun o;
  return o;
}

// A straight chamfer is cut as a prism over its edge, so past an end face that leans out over the
// cut, like an earlier 45 degree chamfer or a fillet, it leaves a step where OCCT's chamfer runs on.
inline bool steps_past_end(const TopoDS_Shape &shape, const TopoDS_Edge &edge, const std::vector<TopoDS_Shape> &edges,
                           double s, gp_Pnt &at) {
  std::vector<TopoDS_Face> faces = faces_of(shape, edge);
  if (faces.size() != 2 || !(s > 0)) return false;
  gp_Vec n[2];
  for (int k = 0; k < 2; ++k) {
    BRepAdaptor_Surface sf(faces[k]);
    if (sf.GetType() != GeomAbs_Plane) return false;
    gp_Dir d = sf.Plane().Axis().Direction();
    if (faces[k].Orientation() == TopAbs_REVERSED) d.Reverse();
    n[k] = gp_Vec(d);
  }
  TopoDS_Vertex v[2];
  TopExp::Vertices(edge, v[0], v[1]);
  if (v[0].IsNull() || v[1].IsNull()) return false;
  gp_Pnt P[2] = {BRep_Tool::Pnt(v[0]), BRep_Tool::Pnt(v[1])};
  gp_Vec T(P[0], P[1]);
  if (T.Magnitude() < 1e-9) return false;
  T.Normalize();
  gp_Vec in[2];
  for (int k = 0; k < 2; ++k) {
    in[k] = T.Crossed(n[k]);
    if (in[k].Magnitude() < 1e-9) return false;
    in[k].Normalize();
    if (in[k].Dot(n[1 - k]) > 0) in[k].Reverse();
  }
  BRepClass3d_SolidClassifier cls(shape);
  const double share[3][2] = {{1.0 / 3, 1.0 / 3}, {0.7, 0.15}, {0.15, 0.7}};
  for (int end = 0; end < 2; ++end) {
    bool shared = false;
    for (const TopoDS_Shape &e : edges)
      if (!e.IsSame(edge) && touches(e, {v[end]})) shared = true;
    if (shared) continue;
    gp_Vec out = end == 0 ? T.Reversed() : T;
    for (const auto &w : share) {
      gp_Pnt q = P[end].Translated(out * (0.1 * s) + in[0] * (s * w[0]) + in[1] * (s * w[1]));
      cls.Perform(q, 1e-7);
      if (cls.State() == TopAbs_IN) {
        at = P[end];
        return true;
      }
    }
  }
  return false;
}

// The region (X - on) . in within [0, R], 2R across round `centre`'s foot on the plane.
inline TopoDS_Shape slab(const gp_Pnt &on, const gp_Vec &in, const gp_Pnt &centre, double R) {
  gp_Dir z(in);
  gp_Vec zv(z);
  gp_Pnt foot = centre.Translated(zv.Multiplied(-gp_Vec(on, centre).Dot(zv)));
  gp_Ax2 ax(foot, z);
  gp_Pnt origin = foot.Translated(gp_Vec(ax.XDirection()).Multiplied(-R) + gp_Vec(ax.YDirection()).Multiplied(-R));
  return BRepPrimAPI_MakeBox(gp_Ax2(origin, z, ax.XDirection()), 2 * R, 2 * R, R).Shape();
}

// Two straight chamfers end square to their edges, so at an inside corner of the face they share neither cuts
// past both ends, where the body lies above both chamfer planes: the mitre wedge, tan(turn / 2) d^3 / 3 for equal
// distances. Bounded under the shared face, it leaves alone a boss standing on that face.
inline Opt<TopoDS_Shape> mitre(const ChamferEnd &a, const ChamferEnd &b, double fuzz) {
  int ia = -1, ib = -1;
  for (int i = 0; i < 2; ++i)
    for (int j = 0; j < 2; ++j)
      if (a.faces[i].IsSame(b.faces[j])) ia = i, ib = j;
  if (ia < 0 || a.faces[1 - ia].IsSame(b.faces[1 - ib])) return {};
  if (BRepAdaptor_Surface(a.faces[ia]).GetType() != GeomAbs_Plane) return {};
  gp_Vec inA(a.at, a.Q[ia]), inB(b.at, b.Q[ib]);
  if (inA.Magnitude() < 1e-12 || inB.Magnitude() < 1e-12) return {};
  inA.Normalize();
  inB.Normalize();
  if (b.into.Dot(inA) > -1e-6 || a.into.Dot(inB) > -1e-6) return {};
  double half = std::sin(0.5 * a.into.Angle(b.into));
  if (half < 0.1) {
    if (!sizing()) throw Unmitred(a.at);
    lenient() = true;
    return {};
  }
  double reach = 0;
  for (int k = 0; k < 2; ++k) reach = std::max({reach, a.at.Distance(a.Q[k]), b.at.Distance(b.Q[k])});
  double R = 4 * reach / half + 10 * fuzz, e = std::max(0.02 * reach, 0.01);
  gp_Vec down = gp_Vec(a.at, a.Q[1 - ia]);
  gp_Vec nF = inA.Crossed(a.into);
  if (nF.Dot(down) < 0) nF.Reverse();
  std::vector<TopoDS_Shape> slabs = {slab(a.at.Translated(nF.Normalized().Multiplied(-e)), nF, a.at, R),
                                     slab(a.at, a.into.Reversed(), a.at, R), slab(b.at, b.into.Reversed(), b.at, R)};
  for (const ChamferEnd *c : {&a, &b}) {
    int f = c == &a ? ia : ib;
    gp_Vec n = gp_Vec(c->Q[f], c->Q[1 - f]).Crossed(c->into);
    if (n.Magnitude() < 1e-12) return {};
    if (n.Dot(gp_Vec(c->Q[f], c->at)) < 0) n.Reverse();
    slabs.push_back(slab(c->Q[f], n, a.at, R));
  }
  TopoDS_Shape out = slabs[0];
  for (size_t k = 1; k < slabs.size(); ++k) out = boolean(Op::Common, out, {slabs[k]}, 0.0);
  if (volume(out) < 1e-9) return {};
  return out;
}

// Three chamfers at a convex corner cut past it, leaving the pyramid under OCCT's triangle through the setback meets
// (152.38 too much on a 20 x 20 x 10 block at 4/10). Only on square faces is OCCT's corner that triangle.
inline Opt<TopoDS_Shape> corner_pyramid(const ChamferEnd *const *c, double fuzz) {
  gp_Pnt meet[3], on[3];
  gp_Vec n[3];
  gp_Dir across[3];
  for (int k = 0; k < 3; ++k) {
    const ChamferEnd &a = *c[k], &b = *c[(k + 1) % 3];
    int ia = -1, ib = -1, shared = 0;
    for (int i = 0; i < 2; ++i)
      for (int j = 0; j < 2; ++j)
        if (a.faces[i].IsSame(b.faces[j])) ia = i, ib = j, ++shared;
    if (shared != 1 || BRepAdaptor_Surface(a.faces[ia]).GetType() != GeomAbs_Plane) return {};
    across[k] = BRepAdaptor_Surface(a.faces[ia]).Plane().Axis().Direction();
    gp_Vec u = a.into, v = b.into, w(b.Q[ib], a.Q[ia]);
    double uu = u.Dot(u), uv = u.Dot(v), vv = v.Dot(v), den = uu * vv - uv * uv;
    if (den < 1e-12 * uu * vv) return {};
    double s = (uv * v.Dot(w) - vv * u.Dot(w)) / den, t = (uu * v.Dot(w) - uv * u.Dot(w)) / den;
    gp_Pnt pa = a.Q[ia].Translated(u.Multiplied(s)), pb = b.Q[ib].Translated(v.Multiplied(t));
    if (s <= 0 || t <= 0 || pa.Distance(pb) > fuzz) return {};
    meet[k] = gp_Pnt(0.5 * (pa.XYZ() + pb.XYZ()));
    n[k] = gp_Vec(a.Q[0], a.Q[1]).Crossed(a.into);
    if (n[k].Magnitude() < 1e-12) return {};
    n[k].Normalize();
    if (n[k].Dot(gp_Vec(a.Q[0], a.at)) > 0) n[k].Reverse();
    on[k] = a.Q[0];
  }
  for (int k = 0; k < 3; ++k)
    if (std::abs(across[k].Dot(across[(k + 1) % 3])) > 1e-6) return {};
  const gp_Pnt &tip = c[0]->at;
  gp_Vec m = gp_Vec(meet[0], meet[1]).Crossed(gp_Vec(meet[0], meet[2]));
  if (m.Magnitude() < 1e-12) return {};
  m.Normalize();
  if (m.Dot(gp_Vec(meet[0], tip)) < 0) m.Reverse();
  double rows[3][3], rhs[3];
  for (int k = 0; k < 3; ++k) {
    rows[k][0] = n[k].X(), rows[k][1] = n[k].Y(), rows[k][2] = n[k].Z();
    rhs[k] = n[k].Dot(V(on[k]));
  }
  Opt<gp_Vec> apex = solve3(rows, rhs);
  if (!apex) return {};
  for (int k = 0; k < 3; ++k)
    for (int j = 0; j < 3; ++j)
      if (n[j].Dot(gp_Vec(on[j], meet[k])) < -fuzz) return {};
  double h = m.Dot(*apex - V(meet[0]));
  if (h < -fuzz) return {};
  if (h < fuzz) return TopoDS_Shape();
  double reach = tip.Distance(P(*apex));
  for (const gp_Pnt &p : meet) reach = std::max(reach, tip.Distance(p));
  double R = 4 * reach + 10 * fuzz, e = std::max(0.02 * reach, 0.01);
  TopoDS_Shape out = slab(meet[0], m, tip, R);
  for (int k = 0; k < 3; ++k)
    out = boolean(Op::Common, out, {slab(on[k].Translated(n[k].Multiplied(-e)), n[k], tip, R)}, 0.0);
  if (volume(out) < 1e-9) return {};
  return out;
}

// OCCT's plate through the setback meets of four convex chamfers strays off them (a pyramid apex at 8.41 built 325.98
// to 369.83 by frame and edge order, the flat cap 314.27). The cap needs the meets coplanar and inside faces. At eight
// OCCT keeps about 72 % of the spike above the meets, so the cap is no model of its corner there.
inline Opt<TopoDS_Shape> corner_cap(const std::vector<const ChamferEnd *> &c, double fuzz) {
  size_t n = c.size();
  std::vector<gp_Pnt> meet;
  std::vector<gp_Vec> nrm(n);
  std::vector<gp_Pnt> on(n);
  for (size_t i = 0; i < n; ++i)
    for (size_t j = i + 1; j < n; ++j) {
      const ChamferEnd &a = *c[i], &b = *c[j];
      int ia = -1, ib = -1, shared = 0;
      for (int p = 0; p < 2; ++p)
        for (int q = 0; q < 2; ++q)
          if (a.faces[p].IsSame(b.faces[q])) ia = p, ib = q, ++shared;
      if (shared == 0) continue;
      BRepAdaptor_Surface face(a.faces[ia]);
      if (shared != 1 || face.GetType() != GeomAbs_Plane) return {};
      gp_Vec u = a.into, v = b.into, w(b.Q[ib], a.Q[ia]);
      double uu = u.Dot(u), uv = u.Dot(v), vv = v.Dot(v), den = uu * vv - uv * uv;
      if (den < 1e-12 * uu * vv) return {};
      double s = (uv * v.Dot(w) - vv * u.Dot(w)) / den, t = (uu * v.Dot(w) - uv * u.Dot(w)) / den;
      gp_Pnt pa = a.Q[ia].Translated(u.Multiplied(s)), pb = b.Q[ib].Translated(v.Multiplied(t));
      if (s <= 0 || t <= 0 || pa.Distance(pb) > fuzz) return {};
      gp_Pnt m(0.5 * (pa.XYZ() + pb.XYZ()));
      double pu, pv;
      ElSLib::Parameters(face.Plane(), m, pu, pv);
      if (BRepClass_FaceClassifier(a.faces[ia], gp_Pnt2d(pu, pv), fuzz).State() != TopAbs_IN) {
        if (!sizing()) throw Unmitred(a.at);
        lenient() = true;
        return {};
      }
      meet.push_back(m);
    }
  if (meet.size() != n) return {};
  for (size_t k = 0; k < n; ++k) {
    const ChamferEnd &a = *c[k];
    nrm[k] = gp_Vec(a.Q[0], a.Q[1]).Crossed(a.into);
    if (nrm[k].Magnitude() < 1e-12) return {};
    nrm[k].Normalize();
    if (nrm[k].Dot(gp_Vec(a.Q[0], a.at)) > 0) nrm[k].Reverse();
    on[k] = a.Q[0];
  }
  gp_XYZ mid(0, 0, 0);
  for (const gp_Pnt &p : meet) mid += p.XYZ();
  gp_Pnt centre(mid / static_cast<double>(n));
  gp_Vec m(0, 0, 0);
  for (size_t i = 0; i < n; ++i)
    for (size_t j = i + 1; j < n; ++j) {
      gp_Vec x = gp_Vec(centre, meet[i]).Crossed(gp_Vec(centre, meet[j]));
      if (x.Magnitude() > m.Magnitude()) m = x;
    }
  if (m.Magnitude() < 1e-12) return {};
  m.Normalize();
  const gp_Pnt &tip = c[0]->at;
  if (m.Dot(gp_Vec(centre, tip)) < 0) m.Reverse();
  for (const gp_Pnt &p : meet) {
    if (std::abs(m.Dot(gp_Vec(centre, p))) > fuzz) return {};
    for (size_t k = 0; k < n; ++k)
      if (nrm[k].Dot(gp_Vec(on[k], p)) < -fuzz) return {};
  }
  double h = m.Dot(gp_Vec(centre, tip));
  if (h < -fuzz) return {};
  if (h < fuzz) return TopoDS_Shape();
  double reach = 0;
  for (const gp_Pnt &p : meet) reach = std::max(reach, tip.Distance(p));
  double R = 4 * reach + 10 * fuzz, e = std::max(0.02 * reach, 0.01);
  TopoDS_Shape out = slab(centre, m, tip, R);
  for (size_t k = 0; k < n; ++k)
    out = boolean(Op::Common, out, {slab(on[k].Translated(nrm[k].Multiplied(-e)), nrm[k], tip, R)}, 0.0);
  if (volume(out) < 1e-9) return {};
  return out;
}

struct RoundTools {
  std::vector<TopoDS_Shape> cut, fuse;
  std::vector<std::pair<TopoDS_Shape, double>> convex;
};

inline RoundTools round_tools(const TopoDS_Shape &shape, const std::vector<TopoDS_Shape> &edges, bool chamfer,
                              double size2, int cont, const std::vector<double> &sizes, bool draft, double profile,
                              double tol) {
  RoundTools out;
  std::vector<Round> rounds;
  Overrun first;
  std::vector<char> second(edges.size(), 0);
  std::vector<std::vector<ChamferEnd>> ends(edges.size());
  bool judged = false;
  blamed().clear();
  if (chamfer && !std::isnan(size2) && size2 != 0) {
    std::vector<double> d1(sizes.begin(), sizes.begin() + std::min(sizes.size(), edges.size()));
    BlSides bs = bl_chamfer_sides(shape, edges, d1, std::vector<double>(d1.size(), size2));
    if (bs.unseen >= 0) {
      blamed() = {static_cast<size_t>(bs.unseen)};
      BRepAdaptor_Curve crv(TopoDS::Edge(edges[bs.unseen]));
      throw TooLarge(Misfit::Overlap, FITS_UNKNOWN, crv.Value(0.5 * (crv.FirstParameter() + crv.LastParameter())));
    }
    second = bs.second;
    judged = bs.kind != BL_SIDES_MAP;
  }
  for (size_t k = 0; k < edges.size(); ++k) {
    check_cancel();
    blamed() = {k};
    Round r;
    r.k = k;
    r.edge = TopoDS::Edge(edges[k]);
    r.size = sizes[k];
    Overrun over;
    auto got = edge_tool(shape, r.edge, chamfer, sizes[k], size2, cont, tol, draft, profile,
                         1.0 + 0.11 * static_cast<double>(k), &r.rests, &over, second[k] != 0, &ends[k]);
    if (over.any && !first.any) first = over;
    auto &dst = got.first > 0 ? out.cut : out.fuse;
    dst.insert(dst.end(), got.second.begin(), got.second.end());
    gp_Pnt step_at;
    if (judged && got.first > 0 && steps_past_end(shape, r.edge, edges, std::min(sizes[k], size2), step_at))
      throw TooLarge(Misfit::IntoBody, FITS_NONE, step_at);
    if (got.first > 0) {
      out.convex.push_back({edges[k], sizes[k]});
      BRepAdaptor_Curve crv(r.edge);
      r.mid = crv.Value(0.5 * (crv.FirstParameter() + crv.LastParameter()));
      r.tools = got.second;
      rounds.push_back(std::move(r));
    }
  }
  blamed().clear();
  rounds_keep_their_rests(rounds, tol);
  // A third chosen edge at the corner adds its own tool after the cuts, so a mitre alone leaves it wrong.
  double by = std::max(tol * 10, 1e-5);
  auto meeting = [&](const gp_Pnt &p) {
    int n = 0;
    for (const TopoDS_Shape &e : edges) {
      TopoDS_Vertex v0, v1;
      TopExp::Vertices(TopoDS::Edge(e), v0, v1);
      if (BRep_Tool::Pnt(v0).Distance(p) < by || BRep_Tool::Pnt(v1).Distance(p) < by) ++n;
    }
    return n;
  };
  for (size_t i = 0; i < ends.size(); ++i)
    for (size_t j = i + 1; j < ends.size(); ++j)
      for (const ChamferEnd &a : ends[i])
        for (const ChamferEnd &b : ends[j]) {
          if (a.at.Distance(b.at) > by) continue;
          Opt<TopoDS_Shape> m = mitre(a, b, by);
          if (!m.has) continue;
          if (meeting(a.at) != 2) {
            if (!sizing()) throw Unmitred(a.at);
            lenient() = true;
            continue;
          }
          out.cut.push_back(m.val);
        }
  std::vector<gp_Pnt> seen;
  for (const std::vector<ChamferEnd> &own : ends)
    for (const ChamferEnd &a : own) {
      bool again = false;
      for (const gp_Pnt &p : seen) again = again || p.Distance(a.at) <= by;
      if (again) continue;
      seen.push_back(a.at);
      std::vector<const ChamferEnd *> here;
      for (const std::vector<ChamferEnd> &other : ends)
        for (const ChamferEnd &b : other)
          if (b.at.Distance(a.at) <= by) here.push_back(&b);
      if (here.size() < 3) continue;
      Opt<TopoDS_Shape> pyramid;
      if (here.size() == 3 && meeting(a.at) == 3) pyramid = corner_pyramid(here.data(), by);
      else if (here.size() == 4 && meeting(a.at) == 4) pyramid = corner_cap(here, by);
      if (pyramid.has) {
        if (!pyramid.val.IsNull()) out.cut.push_back(pyramid.val);
      } else if (!sizing()) {
        throw Unmitred(a.at);
      } else {
        lenient() = true;
      }
    }
  // Only straight chamfers leave ends, so a corner of three convex chamfers with a curved one gets no patch above:
  // a D shaped block at 4/10 built 2004.27 where OCCT, just short of it, builds 1770.88.
  if (chamfer)
    for (const std::pair<TopoDS_Shape, double> &c : out.convex) {
      TopoDS_Vertex vs[2];
      TopExp::Vertices(TopoDS::Edge(c.first), vs[0], vs[1]);
      for (const TopoDS_Vertex &v : vs) {
        if (v.IsNull()) continue;
        gp_Pnt p = BRep_Tool::Pnt(v);
        int convex = 0, straight = 0;
        for (const std::pair<TopoDS_Shape, double> &o : out.convex) {
          TopoDS_Vertex o0, o1;
          TopExp::Vertices(TopoDS::Edge(o.first), o0, o1);
          if ((!o0.IsNull() && BRep_Tool::Pnt(o0).Distance(p) < by) ||
              (!o1.IsNull() && BRep_Tool::Pnt(o1).Distance(p) < by))
            ++convex;
        }
        for (const std::vector<ChamferEnd> &own : ends)
          for (const ChamferEnd &b : own) straight += b.at.Distance(p) < by;
        if (convex >= 3 && straight < convex) {
          if (!sizing()) throw Unmitred(p);
          lenient() = true;
        }
      }
    }
  last_overrun() = first;
  return out;
}

inline double edges_tol(const std::vector<TopoDS_Shape> &edges) {
  double tol = 1e-6;
  for (const TopoDS_Shape &e : edges) tol = std::max(tol, BRep_Tool::Tolerance(TopoDS::Edge(e)));
  return tol;
}

inline TopoDS_Shape section_blend_once(const TopoDS_Shape &shape, const std::vector<TopoDS_Shape> &edges, bool chamfer,
                                      double size2, int cont, const std::vector<double> &sizes, bool draft,
                                      double profile) {
  double tol = edges_tol(edges);
  last_overrun() = Overrun();
  last_creases() = Creases();
  RoundTools rt = round_tools(shape, edges, chamfer, size2, cont, sizes, draft, profile, tol);
  std::vector<TopoDS_Shape> &cut = rt.cut, &fuse = rt.fuse;
  std::vector<std::pair<TopoDS_Shape, double>> &convex = rt.convex;
  std::vector<TopoDS_Shape> corners = chamfer ? std::vector<TopoDS_Shape>() : ball_corners(shape, convex, cont, profile);
  TopoDS_Shape out;
  if (!corners.empty()) {
    try {
      std::vector<TopoDS_Shape> cut2, fuse2;
      // With G3 sections the edge tools cut first left the corner tool an empty
      // or invalid body at every fuzz tried, and the corner tool first did not.
      if (cont >= 3) cut2 = corners;
      for (const TopoDS_Shape &t : cut) cut2.push_back(copy(t));
      if (cont < 3) cut2.insert(cut2.end(), corners.begin(), corners.end());
      for (const TopoDS_Shape &t : fuse) fuse2.push_back(copy(t));
      out = combine(copy(shape), cut2, fuse2, tol, draft);
    } catch (const DraftGaveUp &) {
      throw;
    } catch (const SectionError &) {
    }
  }
  if (out.IsNull()) out = combine(draft ? copy(shape) : shape, cut, fuse, tol, draft);
  return out;
}

inline TopoDS_Shape blend_scaled(const TopoDS_Shape &shape, const std::vector<TopoDS_Shape> &es, bool chamfer,
                                 double size2, int cont, const std::vector<double> &sz, bool draft, double profile,
                                 bool one_shot) {
  one_shot_memo() = {};
  one_shot_memo().never = !one_shot;
  if (draft && one_shot) {
    try {
      return section_blend_once(shape, es, chamfer, size2, cont, sz, true, profile);
    } catch (const DraftGaveUp &) {
      OneShotMemo &memo = one_shot_memo();
      memo.replay = !memo.thinned;
      memo.calls = 0;
    }
  }
  return section_blend_once(shape, es, chamfer, size2, cont, sz, false, profile);
}

// The sizes a refusal offers, by rank: thousandths of a mm below 1 mm and
// hundredths from there.
inline double grid_size(long r) { return r < 1000 ? r / 1000.0 : 1.0 + (r - 1000) / 100.0; }

inline long grid_rank_below(double v) {
  return v < 1.0 ? static_cast<long>(std::floor(v * 1000 + 1e-6))
                 : 1000 + static_cast<long>(std::floor((v - 1.0) * 100 + 1e-6));
}

struct PiecesOnly {
  bool was = pieces_only();
  explicit PiecesOnly(bool on) { pieces_only() = on; }
  ~PiecesOnly() { pieces_only() = was; }
};

// Whether a blend cuts the body apart shows only once it is built, so the size
// that does not is found by building smaller ones on the grid of sizes in mm of
// `unit`, so that an edge offers the same size whatever was asked, for as long
// as a few builds of this one take. That search only counts the pieces of the
// first boolean; from the size it finds, full builds step down to the largest
// that passes every check. Two sizes are built at once, a third of the way
// apart. A fraction of the asked size comes back. Rounds that run into each
// other show before any boolean, so for an `overlap` the largest size they
// keep apart is found first from their tools alone, and builds start there.
inline double split_limit(const TopoDS_Shape &shape, const std::vector<TopoDS_Shape> &es, bool chamfer, double size2,
                          int cont, const std::vector<double> &sz, double unit, bool draft, double profile,
                          bool one_shot, double first_secs, bool overlap = false,
                          std::vector<size_t> blame = {}, TopoDS_Shape *fitted = nullptr) {
  using clock = std::chrono::steady_clock;
  auto started = clock::now();
  double budget = draft ? std::max(1.0, 2 * first_secs) : std::max(10.0, 3 * first_secs);
  auto out_of_time = [&]() { return std::chrono::duration<double>(clock::now() - started).count() > budget; };
  // The largest size built in full as a real build would, which the search ends on unless a corner it lets pass
  // refuses it, so the caller need not build it again.
  std::mutex kept_lock;
  long kept_r = 0;
  TopoDS_Shape kept;
  auto fit = [&](long r) {
    if (fitted && r == kept_r) *fitted = kept;
    return grid_size(r) / unit;
  };
  auto builds = [&](long r, bool quick) {
    PiecesOnly mode(quick);
    Sizing judged;
    double v = grid_size(r);
    BRepBuilderAPI_Copy cp(shape, false);
    std::vector<TopoDS_Shape> ec;
    for (const TopoDS_Shape &e : es) ec.push_back(cp.ModifiedShape(e));
    // Scaled so that asking for v itself builds with the very same sizes.
    std::vector<double> sk;
    for (double x : sz) sk.push_back(x / unit * v);
    lenient() = false;
    try {
      TopoDS_Shape out = blend_scaled(cp.Shape(), ec, chamfer, std::isnan(size2) ? size2 : size2 / unit * v, cont, sk,
                                      draft, profile, one_shot);
      // A two distance chamfer's corners are judged before any build, which the search skips.
      std::lock_guard<std::mutex> hold(kept_lock);
      if (!quick && fitted && !lenient() && std::isnan(size2) && r > kept_r) kept_r = r, kept = out;
    } catch (const Cancelled &) {
      throw;
    } catch (const SectionError &) {
      return false;
    } catch (const Standard_Failure &) {
      return false;
    }
    return true;
  };
  auto both = [&](long a, long b, bool quick, bool &oka, bool &okb) {
    std::exception_ptr failed;
    const Message_ProgressRange range = next_range();
    std::thread other([&]() {
      CancelScope cancel(range);
      try {
        okb = builds(b, quick);
      } catch (...) {
        failed = std::current_exception();
      }
    });
    try {
      oka = builds(a, quick);
    } catch (...) {
      other.join();
      throw;
    }
    other.join();
    if (failed) std::rethrow_exception(failed);
  };
  auto search = [&](long &lo, long &hi, bool quick) {
    while (hi - lo > 1) {
      if (out_of_time()) return false;
      if (hi - lo == 2) {
        (builds(lo + 1, quick) ? lo : hi) = lo + 1;
        continue;
      }
      long b = lo + (hi - lo) / 3, a = lo + 2 * (hi - lo) / 3;
      bool oka = false, okb = false;
      both(a, b, quick, oka, okb);
      if (oka)
        lo = a;
      else if (okb)
        lo = b, hi = a;
      else
        hi = b;
    }
    return true;
  };
  long lo = 0, hi = grid_rank_below(unit);
  if (grid_size(hi) < unit - 1e-9) ++hi;
  if (overlap) {
    auto apart = [&](long r, const std::vector<size_t> &only) {
      Sizing judged;
      double v = grid_size(r);
      BRepBuilderAPI_Copy cp(shape, false);
      std::vector<TopoDS_Shape> ec;
      std::vector<double> sk;
      for (size_t i : only) {
        ec.push_back(cp.ModifiedShape(es[i]));
        sk.push_back(sz[i] / unit * v);
      }
      blamed().clear();
      try {
        round_tools(cp.Shape(), ec, chamfer, std::isnan(size2) ? size2 : size2 / unit * v, cont, sk, draft, profile,
                    edges_tol(ec));
      } catch (const Cancelled &) {
        throw;
      } catch (const SectionError &) {
        for (size_t &b : blamed()) b = only[b];
        return false;
      } catch (const Standard_Failure &) {
        for (size_t &b : blamed()) b = only[b];
        return false;
      }
      return true;
    };
    std::vector<size_t> all(es.size());
    for (size_t i = 0; i < all.size(); ++i) all[i] = i;
    blame.erase(std::remove_if(blame.begin(), blame.end(), [&](size_t i) { return i >= es.size(); }), blame.end());
    // Every try builds the tool of each edge, seconds on a plate of 200 holes, so the search runs on the edges the
    // last refusal was down to, and only the size it lands on is tried with all of them. Fewer edges refuse no
    // size more edges keep, so a size all of them refuse bounds the search from above. Not so for a two-distance
    // chamfer, whose sides are read off the whole set, and after a few rounds the whole set is quicker.
    if (!std::isnan(size2)) blame.clear();
    long olo = 0, ohi = hi;
    for (int rounds = 1;; ++rounds) {
      const std::vector<size_t> &on = blame.empty() ? all : blame;
      long a = olo, b = ohi;
      while (b - a > 1) {
        long m = a + (b - a) / 2;
        (apart(m, on) ? a : b) = m;
      }
      ohi = b;
      if (blame.empty() || a <= olo) {
        olo = a;
        break;
      }
      if (apart(a, all)) {
        olo = a;
        break;
      }
      ohi = a;
      size_t had = blame.size();
      for (size_t i : blamed())
        if (std::find(blame.begin(), blame.end(), i) == blame.end()) blame.push_back(i);
      if (blame.size() == had || rounds == 3) blame.clear();
    }
    if (olo <= 0) return FITS_NONE;
    // The full builds below try olo and the size under it side by side, so a quick build of olo first is seconds
    // spent on an answer they give anyway.
    lo = olo;
    hi = olo + 1;
  }
  bool whole = search(lo, hi, true);
  if (lo <= 0) return whole ? FITS_NONE : FITS_UNKNOWN;
  bool at = false, under = false;
  if (lo > 1)
    both(lo, lo - 1, false, at, under);
  else
    at = builds(lo, false);
  if (at) return fit(lo);
  if (under) return fit(lo - 1);
  if (!whole) return FITS_UNKNOWN;
  hi = lo - 1;
  lo = 0;
  for (long step = 2; hi - step > 0; step *= 4) {
    if (out_of_time()) return FITS_UNKNOWN;
    long a = hi - step, b = std::max(0L, hi - 2 * step);
    bool oka = false, okb = false;
    if (b > 0)
      both(a, b, false, oka, okb);
    else
      oka = builds(a, false);
    if (oka) {
      lo = a;
      break;
    }
    if (okb) {
      lo = b;
      hi = a;
      break;
    }
    hi = b > 0 ? b : a;
    if (b == 0) break;
  }
  if (!search(lo, hi, false)) return lo > 0 ? fit(lo) : FITS_UNKNOWN;
  return lo > 0 ? fit(lo) : FITS_NONE;
}

} // namespace secblend

// the Python engine's `section_blend.py` `section_blend`. `cont` the continuity with the faces, 1, 2 or 3.
// size2 NaN for none. status 0 built,
// 1 SectionBlendError (message is its sentence), 2 any other exception (its class),
// 3 cancelled through `progress`, 4 the blend does not fit an edge (message is
// "why fits x y z": fits the largest size in mm of `unit` that does, -1 when
// none does, -2 when the search ran out of time, x y z a point on the edge;
// the shape returned is then the body built at fits, when the search built it).
// Built, the message may be "overrun fits x y z": a round there runs past one
// of its faces, and fits is the largest size at which it rests on both. After a
// ";" or alone it may be "crease n x y z": at n corners rounds cross unpatched.
// Without `sizing` that search is left out and fits is -2.
// `unit` is the size asked for, which `sizes` and `size2` scale with.
inline std::unique_ptr<TopoDS_Shape> blend_section(const TopoDS_Shape &shape, const TopoDS_Shape &edges, bool chamfer,
                                                   rust::Slice<const double> sizes, double size2, double unit, int32_t cont,
                                                   bool draft, double profile, bool one_shot, bool sizing,
                                                   const Message_ProgressRange &progress, int32_t &status,
                                                   rust::String &message) {
  secblend::CancelScope cancel(progress);
  secblend::blamed().clear();
  std::vector<TopoDS_Shape> es;
  for (TopoDS_Iterator it(edges); it.More(); it.Next()) es.push_back(it.Value());
  std::vector<double> sz(sizes.begin(), sizes.end());
  TopoDS_Shape fitted;
  try {
    bool bad = false;
    for (double x : sz) bad = bad || !(x > 0);
    if (bad || !(unit > 0) || (!std::isnan(size2) && !(size2 > 0)))
      throw secblend::err("the size must be greater than 0");
    if (cont < 1 || cont > 3) throw secblend::err("the continuity must be 1, 2 or 3");
    // Failed booleans raise tolerances in place, so the search starts from a copy.
    BRepBuilderAPI_Copy pristine(shape, false);
    std::vector<TopoDS_Shape> pristine_es;
    for (const TopoDS_Shape &e : es) pristine_es.push_back(pristine.ModifiedShape(e));
    // The section build ends both chamfers square at an inside corner and leaves their mitre standing, and
    // only OCCT builds a set that fits there right, so no size is offered.
    if (chamfer && !std::isnan(size2)) {
      BlSides bs = bl_chamfer_sides(shape, es, sz, std::vector<double>(sz.size(), size2));
      if (bs.cornered >= 0 && (bs.kind == BL_SIDES_FIT || bs.kind == BL_SIDES_MAP_FITS)) {
        BRepAdaptor_Curve crv(TopoDS::Edge(es[bs.cornered]));
        throw secblend::TooLarge(secblend::Misfit::Overlap, secblend::FITS_UNKNOWN,
                                 crv.Value(0.5 * (crv.FirstParameter() + crv.LastParameter())));
      }
    }
    auto started = std::chrono::steady_clock::now();
    try {
      TopoDS_Shape out = secblend::blend_scaled(shape, es, chamfer, size2, cont, sz, draft, profile, one_shot);
      status = 0;
      const secblend::Overrun &over = secblend::last_overrun();
      if (over.any) {
        char buf[160];
        std::snprintf(buf, sizeof buf, "overrun %.17g %.17g %.17g %.17g", over.fits > 0 ? over.fits * unit : over.fits,
                      over.at.X(), over.at.Y(), over.at.Z());
        message = buf;
      }
      const secblend::Creases &creases = secblend::last_creases();
      if (creases.n > 0) {
        char buf[160];
        std::snprintf(buf, sizeof buf, "crease %d %.17g %.17g %.17g", creases.n, creases.at.X(), creases.at.Y(),
                      creases.at.Z());
        message = over.any ? std::string(message.c_str()) + ";" + buf : std::string(buf);
      }
      return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(out));
    } catch (const secblend::Unmitred &) {
      throw;
    } catch (secblend::TooLarge &e) {
      if (e.why != secblend::Misfit::Split && e.why != secblend::Misfit::Overlap) throw;
      double secs = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
      if (e.why == secblend::Misfit::Split) {
        BRepAdaptor_Curve crv(TopoDS::Edge(es.front()));
        e.at = crv.Value(0.5 * (crv.FirstParameter() + crv.LastParameter()));
      }
      e.fits = secblend::FITS_UNKNOWN;
      if (!sizing) throw;
      e.fits = secblend::split_limit(pristine.Shape(), pristine_es, chamfer, size2, cont, sz, unit, draft, profile,
                                     one_shot, secs, e.why == secblend::Misfit::Overlap, secblend::blamed(), &fitted);
      throw;
    }
  } catch (const secblend::Cancelled &) {
    status = 3;
    message = "cancelled";
  } catch (const secblend::TooLarge &e) {
    status = 4;
    char buf[160];
    std::snprintf(buf, sizeof buf, "%d %.17g %.17g %.17g %.17g", static_cast<int>(e.why),
                  e.fits > 0 ? e.fits * unit : e.fits, e.at.X(), e.at.Y(), e.at.Z());
    message = buf;
    if (e.fits > 0 && !fitted.IsNull()) return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(fitted));
  } catch (const secblend::SectionError &e) {
    status = 1;
    message = e.msg;
  } catch (const Standard_Failure &e) {
    status = 2;
    message = e.DynamicType()->Name();
  } catch (const std::exception &e) {
    status = 2;
    message = e.what();
  } catch (...) {
    status = 2;
    message = "Standard_Failure";
  }
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape());
}

// Whether both faces of `edge` are flat across it, so that a blend there scales with its size.
inline bool blend_flat_across(const TopoDS_Shape &shape, const TopoDS_Shape &edge) {
  try {
    const TopoDS_Edge &e = TopoDS::Edge(edge);
    for (const TopoDS_Face &f : secblend::faces_of(shape, e))
      if (!secblend::flat_across(e, f, 1.0)) return false;
    return true;
  } catch (...) {
    return false;
  }
}
