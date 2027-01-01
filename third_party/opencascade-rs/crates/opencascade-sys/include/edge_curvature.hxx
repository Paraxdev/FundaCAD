#pragma once

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Curve2d.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <TopExp.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <cmath>

// A face is flat across an edge for a G2 or G3 fillet of radius R while its
// curvature across the edge times R stays below this.
const double FLAT_ACROSS = 1e-6;

// The curvature an edge reports when it cannot be read, so no radius takes the face for flat.
const double CURVATURE_UNKNOWN = 1e30;

// The normal curvature of the surface in tangent direction `d`, signed
// against the surface's own normal, NaN where it is not defined.
inline double normal_curvature(BRepLProp_SLProps &props, const gp_Vec &d) {
  if (!props.IsCurvatureDefined()) return NAN;
  if (props.IsUmbilic()) return props.MeanCurvature();
  gp_Dir dmax, dmin;
  props.CurvatureDirections(dmax, dmin);
  double c = d.Dot(gp_Vec(dmax));
  return props.MaxCurvature() * c * c + props.MinCurvature() * (1 - c * c);
}

// How a surface leaves its tangent line: the curvature along the unit normal n, and the rate that grows at per mm.
struct Bend {
  double k = 0, rate = 0;
};

// The bend of the surface's own curve through (u, v) along the unit tangent t, in the plane of t and n.
inline bool bend_at(const Handle(Geom_Surface) &s, double u, double v, const gp_Vec &n, const gp_Vec &t, Bend &out) {
  gp_Pnt p;
  gp_Vec su, sv, suu, svv, suv, suuu, svvv, suuv, suvv;
  s->D3(u, v, p, su, sv, suu, svv, suv, suuu, svvv, suuv, suvv);
  double e = su.Dot(su), f = su.Dot(sv), g = sv.Dot(sv), det = e * g - f * f;
  if (!(det > 1e-24 * std::max(1.0, e * g))) return false;
  auto solve = [&](const gp_Vec &w, double &a, double &b) {
    double wu = w.Dot(su), wv = w.Dot(sv);
    a = (wu * g - wv * f) / det;
    b = (wv * e - wu * f) / det;
  };
  double a, b, c, d;
  solve(t, a, b);
  gp_Vec second = suu.Multiplied(a * a) + suv.Multiplied(2 * a * b) + svv.Multiplied(b * b);
  solve(second.Reversed(), c, d);
  gp_Vec third = suuu.Multiplied(a * a * a) + suuv.Multiplied(3 * a * a * b) + suvv.Multiplied(3 * a * b * b) +
                 svvv.Multiplied(b * b * b);
  gp_Vec mixed = suu.Multiplied(a * c) + suv.Multiplied(a * d + b * c) + svv.Multiplied(b * d);
  out.k = n.Dot(second);
  out.rate = n.Dot(third) + 3 * n.Dot(mixed);
  return std::isfinite(out.k) && std::isfinite(out.rate);
}

// The larger principal curvature at (u, v), counted positive where the surface bends towards `n`.
inline double tightest_at(const Handle(Geom_Surface) &s, double u, double v, const gp_Vec &n) {
  gp_Pnt p;
  gp_Vec su, sv, suu, svv, suv;
  s->D2(u, v, p, su, sv, suu, svv, suv);
  double e = su.Dot(su), f = su.Dot(sv), g = sv.Dot(sv), det = e * g - f * f;
  if (!(det > 1e-24 * std::max(1.0, e * g))) return CURVATURE_UNKNOWN;
  double l = n.Dot(suu), m = n.Dot(suv), q = n.Dot(svv);
  double mean = (e * q - 2 * f * m + g * l) / (2 * det), gauss = (l * q - m * m) / det;
  return mean + std::sqrt(std::max(0.0, mean * mean - gauss));
}

// The largest normal curvature of `face` across `edge`, in its tangent plane
// perpendicular to the edge, sampled along the edge; -1 when it cannot be read.
inline double face_curvature_across(const TopoDS_Edge &edge, const TopoDS_Face &face) {
  try {
    BRepAdaptor_Surface surf(face, false);
    if (surf.GetType() == GeomAbs_Plane) return 0.0;
    BRepAdaptor_Curve crv(edge);
    BRepAdaptor_Curve2d pc(edge, face);
    double t0 = crv.FirstParameter(), t1 = crv.LastParameter();
    double worst = 0.0;
    const double fracs[5] = {0.1, 0.3, 0.5, 0.7, 0.9};
    for (double f : fracs) {
      double t = t0 + (t1 - t0) * f;
      gp_Pnt p;
      gp_Vec T;
      crv.D1(t, p, T);
      if (T.Magnitude() < 1e-12) return -1.0;
      gp_Pnt2d uv = pc.Value(t);
      BRepLProp_SLProps props(surf, uv.X(), uv.Y(), 2, 1e-9);
      if (!props.IsNormalDefined()) return -1.0;
      gp_Vec d = gp_Vec(props.Normal()).Crossed(T);
      if (d.Magnitude() < 1e-12) return -1.0;
      double k = normal_curvature(props, d.Normalized());
      if (std::isnan(k)) return -1.0;
      worst = std::max(worst, std::abs(k));
    }
    return worst;
  } catch (...) {
    return -1.0;
  }
}

// The angle in degrees between the normals of `a` and `b` halfway along the edge's length, the point where a chord
// sized fillet takes its radius (blend_dihedral_deg at a pick's mid point); -1 where a normal is not defined.
inline double edge_dihedral_deg(const TopoDS_Edge &edge, const TopoDS_Face &a, const TopoDS_Face &b) {
  try {
    BRepAdaptor_Curve crv(edge);
    double t = GCPnts_AbscissaPoint(crv, GCPnts_AbscissaPoint::Length(crv) * 0.5, crv.FirstParameter()).Parameter();
    gp_Vec n[2];
    const TopoDS_Face *faces[2] = {&a, &b};
    for (int k = 0; k < 2; ++k) {
      gp_Pnt2d uv = BRepAdaptor_Curve2d(edge, *faces[k]).Value(t);
      gp_Pnt p;
      gp_Vec du, dv;
      BRepAdaptor_Surface(*faces[k]).D1(uv.X(), uv.Y(), p, du, dv);
      n[k] = du.Crossed(dv);
      if (n[k].Magnitude() < 1e-12) return -1.0;
      n[k].Normalize();
    }
    return std::acos(std::max(-1.0, std::min(1.0, n[0].Dot(n[1])))) * 180.0 / 3.14159265358979323846;
  } catch (...) {
    return -1.0;
  }
}

// Whether the faces, as they are turned in their body, meet at a real angle all along the edge.
inline bool edge_is_sharp(const TopoDS_Edge &edge, const TopoDS_Face &a, const TopoDS_Face &b) {
  const double least = 1.0 * 3.14159265358979323846 / 180.0;
  try {
    double t0 = 0, t1 = 0;
    BRep_Tool::Range(edge, t0, t1);
    const TopoDS_Face *faces[2] = {&a, &b};
    for (int i = 0; i <= 4; ++i) {
      double t = t0 + (t1 - t0) * (0.05 + 0.225 * i);
      gp_Vec n[2];
      for (int k = 0; k < 2; ++k) {
        gp_Pnt2d uv = BRepAdaptor_Curve2d(edge, *faces[k]).Value(t);
        gp_Pnt p;
        gp_Vec du, dv;
        BRepAdaptor_Surface(*faces[k]).D1(uv.X(), uv.Y(), p, du, dv);
        n[k] = du.Crossed(dv);
        if (n[k].Magnitude() < 1e-12) return false;
        if (faces[k]->Orientation() == TopAbs_REVERSED) n[k].Reverse();
      }
      double angle = n[0].Angle(n[1]);
      if (angle < least || angle > 3.14159265358979323846 - least) return false;
    }
    return true;
  } catch (...) {
    return false;
  }
}

// Note: a fillet that rolls over a sharp edge beside it leaves its own new piece of that edge flagged tangent. The
// next fillet trusts the flag, stops there and is refused at every size, so the flag goes where the faces are sharp.
inline void unflag_sharp_edges(const TopoDS_Shape &shape) {
  TopTools_IndexedDataMapOfShapeListOfShape map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  BRep_Builder builder;
  for (int i = 1; i <= map.Extent(); ++i) {
    const TopTools_ListOfShape &l = map.FindFromIndex(i);
    if (l.Size() != 2 || l.First().IsSame(l.Last())) continue;
    const TopoDS_Edge &e = TopoDS::Edge(map.FindKey(i));
    const TopoDS_Face &a = TopoDS::Face(l.First()), &b = TopoDS::Face(l.Last());
    if (BRep_Tool::Degenerated(e) || BRep_Tool::Continuity(e, a, b) == GeomAbs_C0) continue;
    if (edge_is_sharp(e, a, b)) builder.Continuity(e, a, b, GeomAbs_C0);
  }
}
