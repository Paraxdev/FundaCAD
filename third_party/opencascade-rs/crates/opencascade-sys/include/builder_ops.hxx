// Whole operations the FundaCAD timeline builder needs, each one call from Rust.
// They mirror what build123d does for the Python engine's `builder.py` and its helpers, so the
// same document meets the same OpenCASCADE calls in both engines.
#pragma once
#include "rust/cxx.h"
#include <bindings_common.hxx>
#include "message_progress.hxx"

#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_Builder.hxx>
#include <BOPAlgo_Splitter.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <OSD_Parallel.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepLib.hxx>
#include <BRepLib_FindSurface.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepTools.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_ListIteratorOfListOfCurveRepresentation.hxx>
#include <BRep_ListIteratorOfListOfPointRepresentation.hxx>
#include <BRep_PointOnCurve.hxx>
#include <BRep_PointOnCurveOnSurface.hxx>
#include <BRep_PointOnSurface.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_TFace.hxx>
#include <BRep_TVertex.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <GCE2d_MakeSegment.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_IntSS.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <TColStd_Array1OfInteger.hxx>
#include <TColStd_Array1OfReal.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TColgp_Array2OfPnt.hxx>
#include <GCPnts_QuasiUniformDeflection.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <IntCurvesFace_Intersector.hxx>
#include <Geom_Surface.hxx>
#include <LocOpe_DPrism.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeFix_Face.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeFix_Solid.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TColgp_HArray1OfPnt.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <NCollection_DataMap.hxx>
#include <TopTools_HSequenceOfShape.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Elips.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Quaternion.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <limits>
#include <list>
#include <mutex>
#include <unordered_map>
#include <utility>
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

using BoShape = std::unique_ptr<TopoDS_Shape>;
using BoShapes = std::unique_ptr<std::vector<TopoDS_Shape>>;

// An OpenCASCADE failure reaches Rust as an error named after the exception
// class, the name the Python engine reports as "<feature> failed (<class>)".
#define BO_GUARD(body)                                                         \
  try {                                                                        \
    body                                                                       \
  } catch (Standard_Failure & e) {                                             \
    throw std::runtime_error(e.DynamicType()->Name());                         \
  } catch (std::exception &) {                                                 \
    throw;                                                                     \
  } catch (...) {                                                              \
    throw std::runtime_error("Standard_Failure");                              \
  }

inline BoShape bo_own(const TopoDS_Shape &s) { return BoShape(new TopoDS_Shape(s)); }

inline BoShape bo_null() { return BoShape(new TopoDS_Shape()); }

inline bool bo_is_null(const TopoDS_Shape &s) { return s.IsNull(); }

inline int bo_shape_type(const TopoDS_Shape &s) {
  return s.IsNull() ? -1 : static_cast<int>(s.ShapeType());
}

inline bool bo_is_same(const TopoDS_Shape &a, const TopoDS_Shape &b) {
  return a.IsSame(b) && a.Location().IsEqual(b.Location()) &&
         a.Orientation() == b.Orientation();
}

inline bool bo_is_equal(const TopoDS_Shape &a, const TopoDS_Shape &b) { return a.IsEqual(b); }

inline BoShape bo_compound_new() {
  TopoDS_Compound c;
  BRep_Builder b;
  b.MakeCompound(c);
  return bo_own(c);
}

inline void bo_compound_add(TopoDS_Shape &compound, const TopoDS_Shape &s) {
  if (s.IsNull()) return;
  BRep_Builder b;
  b.Add(compound, s);
}

inline BoShapes bo_children(const TopoDS_Shape &s) {
  BoShapes out(new std::vector<TopoDS_Shape>());
  if (s.IsNull()) return out;
  for (TopoDS_Iterator it(s); it.More(); it.Next()) out->push_back(it.Value());
  return out;
}

// 0 solid, 1 shell, 2 face, 3 wire, 4 edge, 5 vertex; each distinct once, in
// exploration order, which is the order build123d's `.faces()` and friends use.
inline TopAbs_ShapeEnum bo_kind(int kind) {
  switch (kind) {
  case 0: return TopAbs_SOLID;
  case 1: return TopAbs_SHELL;
  case 2: return TopAbs_FACE;
  case 3: return TopAbs_WIRE;
  case 4: return TopAbs_EDGE;
  default: return TopAbs_VERTEX;
  }
}

inline BoShapes bo_subshapes(const TopoDS_Shape &s, int kind) {
  BoShapes out(new std::vector<TopoDS_Shape>());
  if (s.IsNull()) return out;
  TopTools_IndexedMapOfShape map;
  TopExp::MapShapes(s, bo_kind(kind), map);
  for (int i = 1; i <= map.Extent(); ++i) out->push_back(map.FindKey(i));
  return out;
}

inline int bo_count(const TopoDS_Shape &s, int kind) {
  if (s.IsNull()) return 0;
  TopTools_IndexedMapOfShape map;
  TopExp::MapShapes(s, bo_kind(kind), map);
  return map.Extent();
}

inline BoShape bo_copy(const TopoDS_Shape &s) {
  BO_GUARD(BRepBuilderAPI_Copy c(s); return bo_own(c.Shape());)
}

// A new TShape with the same point, curves, surface, meshes and tolerances. The representations are copied, since
// BRep_Builder updates a vertex parameter or an edge curve in place.
inline Handle(TopoDS_TShape) bo_copy_tshape(const Handle(TopoDS_TShape) &t) {
  if (Handle(BRep_TVertex) v = Handle(BRep_TVertex)::DownCast(t)) {
    Handle(BRep_TVertex) c = new BRep_TVertex();
    c->Pnt(v->Pnt());
    c->Tolerance(v->Tolerance());
    for (BRep_ListIteratorOfListOfPointRepresentation it(v->Points()); it.More(); it.Next()) {
      const Handle(BRep_PointRepresentation) &p = it.Value();
      if (p->IsPointOnCurve()) {
        c->ChangePoints().Append(new BRep_PointOnCurve(p->Parameter(), p->Curve(), p->Location()));
      } else if (p->IsPointOnCurveOnSurface()) {
        c->ChangePoints().Append(
            new BRep_PointOnCurveOnSurface(p->Parameter(), p->PCurve(), p->Surface(), p->Location()));
      } else if (p->IsPointOnSurface()) {
        c->ChangePoints().Append(
            new BRep_PointOnSurface(p->Parameter(), p->Parameter2(), p->Surface(), p->Location()));
      }
    }
    return c;
  }
  if (Handle(BRep_TEdge) e = Handle(BRep_TEdge)::DownCast(t)) {
    Handle(BRep_TEdge) c = new BRep_TEdge();
    c->Tolerance(e->Tolerance());
    for (BRep_ListIteratorOfListOfCurveRepresentation it(e->Curves()); it.More(); it.Next()) {
      c->ChangeCurves().Append(it.Value()->Copy());
    }
    c->Degenerated(e->Degenerated());
    c->SameParameter(e->SameParameter());
    c->SameRange(e->SameRange());
    return c;
  }
  if (Handle(BRep_TFace) f = Handle(BRep_TFace)::DownCast(t)) {
    Handle(BRep_TFace) c = new BRep_TFace();
    c->Surface(f->Surface());
    c->Location(f->Location());
    c->Tolerance(f->Tolerance());
    c->NaturalRestriction(f->NaturalRestriction());
    c->Triangulations(f->Triangulations(), f->ActiveTriangulation());
    return c;
  }
  return t->EmptyCopy();
}

using BoTShapeCopies = std::unordered_map<const TopoDS_TShape *, TopoDS_Shape>;

inline TopoDS_Shape bo_copy_tree(const TopoDS_Shape &s, BoTShapeCopies &done) {
  auto found = done.find(s.TShape().get());
  TopoDS_Shape base;
  if (found != done.end()) {
    base = found->second;
  } else {
    base.TShape(bo_copy_tshape(s.TShape()));
    BRep_Builder b;
    for (TopoDS_Iterator it(s, false, false); it.More(); it.Next()) {
      b.Add(base, bo_copy_tree(it.Value(), done));
    }
    base.Modified(s.Modified());
    base.Checked(s.Checked());
    base.Orientable(s.Orientable());
    base.Closed(s.Closed());
    base.Infinite(s.Infinite());
    base.Convex(s.Convex());
    done.emplace(s.TShape().get(), base);
  }
  TopoDS_Shape r = base;
  r.Location(s.Location(), false);
  r.Orientation(s.Orientation());
  return r;
}

// New topology over the same curves, surfaces and meshes. BRepBuilderAPI_Copy bakes every location above a vertex
// into its point and adds the inverse, so a later move would land a last bit away from the original's. This keeps
// each sub-shape under its own location instead.
inline BoShape bo_copy_topology(const TopoDS_Shape &s) {
  BO_GUARD(if (s.IsNull()) return bo_own(s); BoTShapeCopies done; return bo_own(bo_copy_tree(s, done));)
}

// --- measurement ------------------------------------------------------------

inline double bo_volume(const TopoDS_Shape &s) {
  if (s.IsNull()) return 0.0;
  BO_GUARD(GProp_GProps p; BRepGProp::VolumeProperties(s, p); return p.Mass();)
}

// Adaptive to a millionth of the body, slow enough to keep for the rare call.
inline double bo_volume_precise(const TopoDS_Shape &s) {
  if (s.IsNull()) return 0.0;
  BO_GUARD(GProp_GProps p; BRepGProp::VolumeProperties(s, p, 1e-6); return p.Mass();)
}

inline double bo_area(const TopoDS_Shape &s) {
  if (s.IsNull()) return 0.0;
  BO_GUARD(GProp_GProps p; BRepGProp::SurfaceProperties(s, p); return p.Mass();)
}

// Exact boxes of faces that were slow to bound, so the next feature's box of
// the same body skips them. A face is its TShape, location and orientation;
// holding it keeps its TShape's address from going to another face.
class BoFaceBoxes {
 public:
  bool find(const TopoDS_Shape &face, Bnd_Box &out) {
    std::lock_guard<std::mutex> lock(m_);
    auto range = idx_.equal_range(face.TShape().get());
    for (auto it = range.first; it != range.second; ++it)
      if (it->second->first.IsEqual(face)) {
        out = it->second->second;
        return true;
      }
    return false;
  }
  void put(const TopoDS_Shape &face, const Bnd_Box &box) {
    std::lock_guard<std::mutex> lock(m_);
    fifo_.emplace_back(face, box);
    idx_.emplace(face.TShape().get(), std::prev(fifo_.end()));
    if (fifo_.size() <= 1024) return;
    auto oldest = fifo_.begin();
    auto range = idx_.equal_range(oldest->first.TShape().get());
    for (auto it = range.first; it != range.second; ++it)
      if (it->second == oldest) {
        idx_.erase(it);
        break;
      }
    fifo_.pop_front();
  }

 private:
  using Entry = std::pair<TopoDS_Shape, Bnd_Box>;
  std::mutex m_;
  std::list<Entry> fifo_;
  std::unordered_multimap<const void *, std::list<Entry>::iterator> idx_;
};

inline BoFaceBoxes &bo_face_boxes() {
  static BoFaceBoxes cache;
  return cache;
}

// BRepBndLib::AddOptimal(s, box, true, false) with its face loop spread over
// OCCT's pool. The serial loop unions each face's own box by min and max,
// which is order free, so this is the serial box to the bit.
inline void bo_add_optimal(const TopoDS_Shape &s, Bnd_Box &box) {
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) faces.push_back(ex.Current());
  if (faces.size() < 8) {
    BRepBndLib::AddOptimal(s, box, true, false);
    return;
  }
  std::vector<Bnd_Box> boxes(faces.size());
  std::atomic<bool> failed{false};
  OSD_Parallel::For(0, (int)faces.size(), [&](int i) {
    try {
      if (bo_face_boxes().find(faces[i], boxes[i])) return;
      auto began = std::chrono::steady_clock::now();
      BRepBndLib::AddOptimal(faces[i], boxes[i], true, false);
      if (std::chrono::steady_clock::now() - began > std::chrono::microseconds(500))
        bo_face_boxes().put(faces[i], boxes[i]);
    } catch (...) {
      failed = true;
    }
  });
  if (failed) {
    BRepBndLib::AddOptimal(s, box, true, false);
    return;
  }
  for (const Bnd_Box &b : boxes) {
    if (b.IsVoid()) continue;
    double x0, y0, z0, x1, y1, z1;
    b.Get(x0, y0, z0, x1, y1, z1);
    box.Update(x0, y0, z0, x1, y1, z1);
  }
  TopoDS_Compound rest;
  BRep_Builder bb;
  bb.MakeCompound(rest);
  bool any = false;
  for (TopExp_Explorer ex(s, TopAbs_EDGE, TopAbs_FACE); ex.More(); ex.Next(), any = true) bb.Add(rest, ex.Current());
  for (TopExp_Explorer ex(s, TopAbs_VERTEX, TopAbs_EDGE); ex.More(); ex.Next(), any = true) bb.Add(rest, ex.Current());
  if (any) BRepBndLib::AddOptimal(rest, box, true, false);
}

// build123d's `bounding_box()`: AddOptimal with triangulation, no shape tolerance.
inline bool bo_bbox(const TopoDS_Shape &s, bool optimal, rust::Slice<double> out) {
  if (s.IsNull() || out.size() < 6) return false;
  Bnd_Box box;
  try {
    if (optimal)
      bo_add_optimal(s, box);
    else
      BRepBndLib::Add(s, box, true);
  } catch (...) {
    return false;
  }
  if (box.IsVoid()) return false;
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  out[0] = x0; out[1] = y0; out[2] = z0; out[3] = x1; out[4] = y1; out[5] = z1;
  return true;
}

// The largest |coordinate| of a control point box, what pick_fuzz scales by.
inline double bo_extent(const TopoDS_Shape &s) {
  if (s.IsNull()) return -1.0;
  Bnd_Box box;
  try {
    BRepBndLib::Add(s, box);
  } catch (...) {
    return -1.0;
  }
  if (box.IsVoid()) return -1.0;
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  double m = 0.0;
  for (double v : {x0, y0, z0, x1, y1, z1}) m = std::max(m, std::abs(v));
  return m;
}

// `bo_face_fp` of a face without a surface, a scan's: its triangles' area and
// the centre of that area.
inline bool bo_scan_fp(const TopoDS_Face &face, const TopLoc_Location &loc, rust::Slice<double> out) {
  TopLoc_Location own;
  Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, own);
  if (tri.IsNull()) return false;
  double area = 0.0;
  gp_XYZ sum(0.0, 0.0, 0.0);
  for (Standard_Integer i = 1; i <= tri->NbTriangles(); ++i) {
    Standard_Integer n1, n2, n3;
    tri->Triangle(i).Get(n1, n2, n3);
    const gp_XYZ a = tri->Node(n1).XYZ(), b = tri->Node(n2).XYZ(), c = tri->Node(n3).XYZ();
    const double part = 0.5 * (b - a).Crossed(c - a).Modulus();
    area += part;
    sum += (a + b + c) * (part / 3.0);
  }
  if (!(area > 0.0) || !std::isfinite(area)) return false;
  gp_Pnt centre(sum / area);
  if (!own.IsIdentity()) centre.Transform(own.Transformation());
  if (!loc.IsIdentity()) centre.Transform(loc.Transformation());
  out[0] = area; out[1] = centre.X(); out[2] = centre.Y(); out[3] = centre.Z();
  return true;
}

// (area, centre) of a face in its own frame, then the location applied, as
// defeature.py `_face_fp` computes it before rounding.
inline bool bo_face_fp(const TopoDS_Shape &shape, rust::Slice<double> out) {
  try {
    if (shape.IsNull() || shape.ShapeType() != TopAbs_FACE || out.size() < 4) return false;
    TopLoc_Location loc = shape.Location();
    TopoDS_Face face = TopoDS::Face(shape.Located(TopLoc_Location()));
    Handle(Geom_Surface) surf = BRep_Tool::Surface(face);
    // A reference scan's face is a bare triangulation. BRepGProp_Face::Normal
    // dereferences the missing surface: Windows turns that into a caught
    // exception, Linux segfaults.
    if (surf.IsNull()) return bo_scan_fp(face, loc, out);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    gp_Pnt c;
    if (GeomLib_IsPlanarSurface(surf, 1e-6).IsPlanar()) {
      c = props.CentreOfMass();
    } else {
      double u0, u1, v0, v1;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      gp_Vec n;
      BRepGProp_Face(face).Normal(0.5 * (u0 + u1), 0.5 * (v0 + v1), c, n);
    }
    if (!loc.IsIdentity()) c.Transform(loc.Transformation());
    out[0] = props.Mass(); out[1] = c.X(); out[2] = c.Y(); out[3] = c.Z();
    return true;
  } catch (...) {
    return false;
  }
}

inline bool bo_center_of_mass(const TopoDS_Shape &s, rust::Slice<double> out) {
  try {
    GProp_GProps p;
    BRepGProp::VolumeProperties(s, p);
    gp_Pnt c = p.CentreOfMass();
    out[0] = c.X(); out[1] = c.Y(); out[2] = c.Z();
    return true;
  } catch (...) {
    return false;
  }
}

inline void bo_transform_point(const TopoDS_Shape &shape, rust::Slice<double> xyz) {
  gp_Pnt p(xyz[0], xyz[1], xyz[2]);
  p.Transform(shape.Location().Transformation());
  xyz[0] = p.X(); xyz[1] = p.Y(); xyz[2] = p.Z();
}

// Solids beyond one shell per solid: a cavity sealed inside a body.
inline int bo_void_count(const TopoDS_Shape &s) {
  return bo_count(s, 1) - bo_count(s, 0);
}

// Whether `edge` lies in `face` only as an INTERNAL or EXTERNAL edge, a line
// drawn on the face rather than a side of it.
inline bool bo_edge_inside_face(const TopoDS_Shape &face, const TopoDS_Shape &edge) {
  bool seen = false;
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    if (!x.Current().IsSame(edge)) continue;
    TopAbs_Orientation o = x.Current().Orientation();
    if (o == TopAbs_FORWARD || o == TopAbs_REVERSED) return false;
    seen = true;
  }
  return seen;
}

// Edges of a solid that bound only one face: the holes in its skin. A seam
// bounds its one face twice, and a degenerate edge or a line drawn inside a
// face (an imprint's, say) bounds none, so none of those counts.
inline int bo_open_edge_count(const TopoDS_Shape &s) {
  int open = 0;
  for (TopExp_Explorer so(s, TopAbs_SOLID); so.More(); so.Next()) {
    TopTools_IndexedMapOfShape faces;
    TopExp::MapShapes(so.Current(), TopAbs_FACE, faces);
    NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> sides;
    for (int i = 1; i <= faces.Extent(); ++i)
      for (TopExp_Explorer x(faces(i), TopAbs_EDGE); x.More(); x.Next()) {
        TopAbs_Orientation o = x.Current().Orientation();
        if (o != TopAbs_FORWARD && o != TopAbs_REVERSED) continue;
        if (BRep_Tool::Degenerated(TopoDS::Edge(x.Current()))) continue;
        if (int *n = sides.ChangeSeek(x.Current())) ++*n;
        else sides.Bind(x.Current(), 1);
      }
    for (NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher>::Iterator it(sides); it.More(); it.Next())
      if (it.Value() == 1) ++open;
  }
  return open;
}

// The edges of one solid counted into n[1..3] as bo_skin_census counts them.
inline void bo_solid_skin(const TopoDS_Shape &solid, int32_t n[4]) {
  typedef NCollection_DataMap<TopoDS_Shape, std::pair<int, int>, TopTools_ShapeMapHasher> Sides;
  Sides sides;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    TopAbs_Orientation fo = f.Current().Orientation();
    if (fo != TopAbs_FORWARD && fo != TopAbs_REVERSED) continue;
    for (TopExp_Explorer x(f.Current(), TopAbs_EDGE); x.More(); x.Next()) {
      TopAbs_Orientation o = x.Current().Orientation();
      if (o != TopAbs_FORWARD && o != TopAbs_REVERSED) continue;
      if (BRep_Tool::Degenerated(TopoDS::Edge(x.Current()))) continue;
      std::pair<int, int> *use = sides.ChangeSeek(x.Current());
      if (!use) {
        sides.Bind(x.Current(), std::make_pair(0, 0));
        use = sides.ChangeSeek(x.Current());
      }
      ++(o == TopAbs_FORWARD ? use->first : use->second);
    }
  }
  for (Sides::Iterator it(sides); it.More(); it.Next()) {
    const int along = it.Value().first, against = it.Value().second;
    if (along + against == 1) ++n[1];
    else if (along + against > 2) ++n[2];
    else if (along != against) ++n[3];
  }
}

// What keeps a shape from being closed solids, counted into `out`: solids,
// edges that bound one face, edges that bound more than two, and edges whose
// two faces disagree about which side is inside (both run along the edge the
// same way). Edges are read per solid and as bo_open_edge_count reads them,
// so a seam bounds its face once each way.
inline void bo_skin_census(const TopoDS_Shape &s, rust::Slice<int32_t> out) {
  int32_t n[4] = {0, 0, 0, 0};
  if (!s.IsNull()) {
    TopTools_IndexedMapOfShape solids;
    TopExp::MapShapes(s, TopAbs_SOLID, solids);
    n[0] = solids.Extent();
    for (int k = 1; k <= solids.Extent(); ++k) bo_solid_skin(solids(k), n);
  }
  for (size_t i = 0; i < out.size() && i < 4; ++i) out[i] = n[i];
}

// The side `face` shows the outside at (u, v), by its own orientation.
inline bool bo_face_out(const TopoDS_Face &face, double u, double v, gp_Pnt &at, gp_Vec &out) {
  gp_Vec du, dv;
  BRepAdaptor_Surface(face, false).D1(u, v, at, du, dv);
  out = du.Crossed(dv);
  if (out.Magnitude() < 1e-12) return false;
  out.Normalize();
  if (face.Orientation() == TopAbs_REVERSED) out.Reverse();
  return true;
}

// Whether a closed solid's faces point into its material: 1 they do, 0 they
// point out, -1 no line gave a clean answer. Asked where a line through one
// of its faces leaves the solid for good: nothing of it lies beyond, so the
// face there has to point onward. A line that leaves through an edge or grazes
// the face is dropped for another. A face is only intersected where its box
// meets the line, which keeps this to microseconds a face, where the volume
// integral takes a hundred times that on an import.
inline int bo_solid_inward(const TopoDS_Shape &solid) {
  try {
    std::vector<std::pair<TopoDS_Face, Bnd_Box>> faces;
    Bnd_Box whole;
    for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
      TopAbs_Orientation o = f.Current().Orientation();
      if (o != TopAbs_FORWARD && o != TopAbs_REVERSED) continue;
      Bnd_Box box;
      BRepBndLib::Add(f.Current(), box);
      if (box.IsVoid()) continue;
      whole.Add(box);
      faces.emplace_back(TopoDS::Face(f.Current()), box);
    }
    if (faces.empty()) return -1;
    const double reach = whole.CornerMin().Distance(whole.CornerMax()) + 1.0;
    const double spots[6][2] = {{0.5, 0.5}, {0.31, 0.37}, {0.71, 0.63}, {0.23, 0.79}, {0.83, 0.29}, {0.41, 0.87}};
    const gp_Dir axes[3] = {gp::DZ(), gp::DX(), gp::DY()};
    for (int k = 0; k < 6; ++k) {
      const TopoDS_Face &from = faces[k * faces.size() / 6].first;
      double u0, u1, v0, v1;
      BRepTools::UVBounds(from, u0, u1, v0, v1);
      gp_Pnt start;
      gp_Vec side;
      bool found = false;
      for (int j = 0; j < 6 && !found; ++j) {
        const double *spot = spots[(k + j) % 6];
        const double u = u0 + spot[0] * (u1 - u0), v = v0 + spot[1] * (v1 - v0);
        found = BRepClass_FaceClassifier(from, gp_Pnt2d(u, v), 1e-7).State() == TopAbs_IN &&
                bo_face_out(from, u, v, start, side);
      }
      if (!found) continue;
      gp_Dir along = axes[0];
      for (const gp_Dir &a : axes)
        if (std::abs(side.Dot(gp_Vec(a))) > std::abs(side.Dot(gp_Vec(along)))) along = a;
      const gp_Lin line(start, along);
      const TopoDS_Face *last = nullptr;
      double w = 0.0, lu = 0.0, lv = 0.0;
      TopAbs_State state = TopAbs_UNKNOWN;
      for (const std::pair<TopoDS_Face, Bnd_Box> &f : faces) {
        if (f.second.IsOut(line)) continue;
        IntCurvesFace_Intersector hit(f.first, 1e-7);
        hit.Perform(line, -reach, reach);
        if (!hit.IsDone()) continue;
        for (int i = 1; i <= hit.NbPnt(); ++i) {
          if (last && hit.WParameter(i) <= w) continue;
          last = &f.first;
          w = hit.WParameter(i);
          lu = hit.UParameter(i);
          lv = hit.VParameter(i);
          state = hit.State(i);
        }
      }
      if (!last || state != TopAbs_IN) continue;
      gp_Pnt at;
      gp_Vec out;
      if (!bo_face_out(*last, lu, lv, at, out)) continue;
      const double onward = out.Dot(gp_Vec(along));
      if (std::abs(onward) < 0.05) continue;
      return onward < 0.0 ? 1 : 0;
    }
  } catch (...) {
  }
  return -1;
}

// A line that says inward is held against the sign of the volume, which is
// exact and slow: one crossing the intersector missed would otherwise turn a
// sound solid over. Sound solids, nearly all there are, never pay for it.
inline bool bo_faces_inward(const TopoDS_Shape &solid) {
  return bo_solid_inward(solid) != 0 && bo_volume(solid) < 0.0;
}

// Solids of the shape whose faces point into their material. Only a solid
// that bo_skin_census finds nothing wrong with has one answer to this.
inline int bo_inward_solids(const TopoDS_Shape &s) {
  if (s.IsNull()) return 0;
  TopTools_IndexedMapOfShape solids;
  TopExp::MapShapes(s, TopAbs_SOLID, solids);
  int inward = 0;
  for (int k = 1; k <= solids.Extent(); ++k) inward += bo_faces_inward(solids(k)) ? 1 : 0;
  return inward;
}

inline TopoDS_Shape bo_outward_walk(const TopoDS_Shape &s) {
  BRep_Builder b;
  if (s.ShapeType() == TopAbs_SOLID) {
    if (!bo_faces_inward(s)) return s;
    TopoDS_Solid out;
    b.MakeSolid(out);
    for (TopoDS_Iterator it(s); it.More(); it.Next()) b.Add(out, it.Value().Reversed());
    return out;
  }
  if (s.ShapeType() != TopAbs_COMPOUND && s.ShapeType() != TopAbs_COMPSOLID) return s;
  TopoDS_Compound out;
  b.MakeCompound(out);
  for (TopoDS_Iterator it(s); it.More(); it.Next()) b.Add(out, bo_outward_walk(it.Value()));
  return out;
}

// The shape with every inward solid's shells turned over. The faces are the
// same ones in the same order, so an index into them holds on both.
inline BoShape bo_turned_outward(const TopoDS_Shape &s) {
  BO_GUARD(return bo_own(s.IsNull() ? s : bo_outward_walk(s));)
}

// The solid's shell when it has one and nothing else, a null shape otherwise.
inline TopoDS_Shape bo_only_shell(const TopoDS_Shape &solid) {
  TopoDS_Iterator it(solid);
  if (!it.More() || it.Value().ShapeType() != TopAbs_SHELL) return TopoDS_Shape();
  TopoDS_Shape shell = it.Value();
  it.Next();
  return it.More() ? TopoDS_Shape() : shell;
}

inline bool bo_is_line(const TopoDS_Edge &e) {
  double a, b;
  Handle(Geom_Curve) c = BRep_Tool::Curve(e, a, b);
  if (c.IsNull()) return false;
  Handle(Geom_TrimmedCurve) t = Handle(Geom_TrimmedCurve)::DownCast(c);
  return (t.IsNull() ? c : t->BasisCurve())->IsKind(STANDARD_TYPE(Geom_Line));
}

// The signed volume of a shape bounded by flat faces with straight edges, from
// its corners alone, NaN when a face is curved or has a curved side. Each
// side's corners in the order its face runs it add up to the face's area times
// its outward normal, in any order of the sides, so no wire is walked. A mesh
// import is all flat faces, which this measures exactly without the volume
// integral.
inline double bo_flat_volume(const TopoDS_Shape &s) {
  const double nan = std::numeric_limits<double>::quiet_NaN();
  double six = 0.0;
  for (TopExp_Explorer f(s, TopAbs_FACE); f.More(); f.Next()) {
    TopAbs_Orientation fo = f.Current().Orientation();
    if (fo != TopAbs_FORWARD && fo != TopAbs_REVERSED) continue;
    TopLoc_Location loc;
    Handle(Geom_Surface) surface = BRep_Tool::Surface(TopoDS::Face(f.Current()), loc);
    if (surface.IsNull() || !surface->IsKind(STANDARD_TYPE(Geom_Plane))) return nan;
    gp_XYZ area(0.0, 0.0, 0.0), on(0.0, 0.0, 0.0);
    bool first = true;
    for (TopExp_Explorer x(f.Current(), TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge &e = TopoDS::Edge(x.Current());
      if (BRep_Tool::Degenerated(e)) continue;
      if (!bo_is_line(e)) return nan;
      const gp_XYZ a = BRep_Tool::Pnt(TopExp::FirstVertex(e, true)).XYZ();
      const gp_XYZ b = BRep_Tool::Pnt(TopExp::LastVertex(e, true)).XYZ();
      if (first) on = a;
      first = false;
      area += a.Crossed(b);
    }
    six += area.Dot(on);
  }
  return six / 6.0;
}

inline double bo_signed_volume(const TopoDS_Shape &s) {
  const double flat = bo_flat_volume(s);
  return std::isnan(flat) ? bo_volume(s) : flat;
}

// Every shell of the solid faces into its material: the outermost ones, and a
// void shell inside one of them, each held the other way round from how it
// should be. Asked only of a solid found facing inward, the rare one.
inline bool bo_every_shell_inward(const TopoDS_Shape &solid) {
  std::vector<std::pair<double, Bnd_Box>> shells;
  for (TopoDS_Iterator it(solid); it.More(); it.Next()) {
    if (it.Value().ShapeType() != TopAbs_SHELL) return false;
    Bnd_Box box;
    BRepBndLib::Add(it.Value(), box);
    shells.emplace_back(bo_signed_volume(it.Value()), box);
  }
  for (size_t i = 0; i < shells.size(); ++i) {
    if (shells[i].second.IsVoid()) return false;
    double x0, y0, z0, x1, y1, z1;
    shells[i].second.Get(x0, y0, z0, x1, y1, z1);
    int around = 0;
    for (size_t j = 0; j < shells.size(); ++j) {
      if (j == i || shells[j].second.IsVoid()) continue;
      double a0, b0, c0, a1, b1, c1;
      shells[j].second.Get(a0, b0, c0, a1, b1, c1);
      if (a0 < x0 && b0 < y0 && c0 < z0 && a1 > x1 && b1 > y1 && c1 > z1) ++around;
    }
    const bool solid_side = around % 2 == 0;
    if (solid_side ? shells[i].first >= 0.0 : shells[i].first <= 0.0) return false;
  }
  return !shells.empty();
}

// Inward with nothing in its skin that leaves it more than one way to face,
// and with a void, each of its shells inward. Asked in that order, so a solid
// that faces outward pays for the cheapest test that says so.
inline bool bo_cleanly_inward(const TopoDS_Shape &solid) {
  const double flat = bo_flat_volume(solid);
  if (std::isnan(flat) ? !bo_faces_inward(solid) : flat >= 0.0) return false;
  int32_t n[4] = {1, 0, 0, 0};
  bo_solid_skin(solid, n);
  if (n[1] != 0 || n[2] != 0 || n[3] != 0) return false;
  return !bo_only_shell(solid).IsNull() || bo_every_shell_inward(solid);
}

inline TopoDS_Shape bo_clean_outward_walk(const TopoDS_Shape &s, int32_t &turned) {
  BRep_Builder b;
  if (s.ShapeType() == TopAbs_SOLID) {
    if (!bo_cleanly_inward(s)) return s;
    ++turned;
    TopoDS_Solid out;
    b.MakeSolid(out);
    for (TopoDS_Iterator it(s); it.More(); it.Next()) b.Add(out, it.Value().Reversed());
    return out;
  }
  if (s.ShapeType() != TopAbs_COMPOUND && s.ShapeType() != TopAbs_COMPSOLID) return s;
  const int32_t was = turned;
  TopoDS_Compound out;
  b.MakeCompound(out);
  for (TopoDS_Iterator it(s); it.More(); it.Next()) b.Add(out, bo_clean_outward_walk(it.Value(), turned));
  return turned == was ? s : TopoDS_Shape(out);
}

// bo_turned_outward for only the solids that are closed and clean, with
// `turned` how many it turned. A solid whose faces disagree with each other
// has no one way to face and is left as it is. With none turned the shape
// comes back as itself, so what it writes does not change.
inline BoShape bo_turned_clean_outward(const TopoDS_Shape &s, int32_t &turned) {
  turned = 0;
  BO_GUARD(return bo_own(s.IsNull() ? s : bo_clean_outward_walk(s, turned));)
}

// Solids the STEP reader turned outward: their one shell is held reversed,
// which only the reader's healing gives a solid read from a file, and they now
// face outward with a clean skin. The reader also reverses the shell of a solid
// whose faces disagree, which leaves it no more outward than before. Only the
// solid's children are visited unless its shell is reversed.
inline int bo_reader_turned_solids(const TopoDS_Shape &s) {
  if (s.IsNull()) return 0;
  TopTools_IndexedMapOfShape solids;
  TopExp::MapShapes(s, TopAbs_SOLID, solids);
  int turned = 0;
  for (int k = 1; k <= solids.Extent(); ++k) {
    TopoDS_Shape shell = bo_only_shell(solids(k));
    if (shell.IsNull() || shell.Orientation() != TopAbs_REVERSED) continue;
    int32_t n[4] = {1, 0, 0, 0};
    bo_solid_skin(solids(k), n);
    if (n[1] == 0 && n[2] == 0 && n[3] == 0 && bo_signed_volume(solids(k)) > 0.0) ++turned;
  }
  return turned;
}

inline void bo_location_translation(const TopoDS_Shape &s, rust::Slice<double> out) {
  gp_XYZ t = s.Location().Transformation().TranslationPart();
  out[0] = t.X(); out[1] = t.Y(); out[2] = t.Z();
}

// --- transforms -------------------------------------------------------------

inline gp_Trsf bo_euler(double rx, double ry, double rz) {
  gp_Quaternion q;
  q.SetEulerAngles(gp_Intrinsic_XYZ, rx * M_PI / 180.0, ry * M_PI / 180.0, rz * M_PI / 180.0);
  gp_Trsf t;
  t.SetRotation(q);
  return t;
}

// `(Pos(d) * Rot(r))` applied to a point.
inline void bo_euler_point(double rx, double ry, double rz, double dx, double dy, double dz,
                           rust::Slice<double> xyz) {
  gp_Trsf t;
  t.SetTranslation(gp_Vec(dx, dy, dz));
  t.Multiply(bo_euler(rx, ry, rz));
  gp_Pnt p(xyz[0], xyz[1], xyz[2]);
  p.Transform(t);
  xyz[0] = p.X(); xyz[1] = p.Y(); xyz[2] = p.Z();
}

// build123d `Rot(rx, ry, rz) * shape`: intrinsic XYZ degrees, as a location.
inline BoShape bo_rotated(const TopoDS_Shape &s, double rx, double ry, double rz) {
  BO_GUARD(return bo_own(s.Moved(TopLoc_Location(bo_euler(rx, ry, rz))));)
}

// Turned `deg` degrees about the line through (ox, oy, oz) along (dx, dy, dz).
inline BoShape bo_rotated_about(const TopoDS_Shape &s, double ox, double oy, double oz, double dx,
                                double dy, double dz, double deg) {
  BO_GUARD(gp_Trsf t; t.SetRotation(gp_Ax1(gp_Pnt(ox, oy, oz), gp_Dir(dx, dy, dz)), deg * M_PI / 180.0);
           return bo_own(s.Moved(TopLoc_Location(t)));)
}

inline BoShape bo_translated(const TopoDS_Shape &s, double dx, double dy, double dz) {
  BO_GUARD(gp_Trsf t; t.SetTranslation(gp_Vec(dx, dy, dz));
           return bo_own(s.Moved(TopLoc_Location(t)));)
}

// The location a plane spec places sketch-local (x, y, 0) at.
inline gp_Trsf bo_plane_trsf(double ox, double oy, double oz, double xx, double xy, double xz,
                             double nx, double ny, double nz) {
  gp_Ax3 ax(gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz), gp_Dir(xx, xy, xz));
  gp_Trsf t;
  t.SetTransformation(ax);
  return t.Inverted();
}

inline BoShape bo_on_plane(const TopoDS_Shape &s, double ox, double oy, double oz, double xx,
                           double xy, double xz, double nx, double ny, double nz) {
  BO_GUARD(return bo_own(s.Moved(TopLoc_Location(bo_plane_trsf(ox, oy, oz, xx, xy, xz, nx, ny, nz))));)
}

// The plane's own frame as gp_Ax3 derives it: [ox oy oz xx xy xz yx yy yz nx ny nz].
inline void bo_plane_frame(double ox, double oy, double oz, double xx, double xy, double xz,
                           double nx, double ny, double nz, rust::Slice<double> out) {
  gp_Ax3 ax(gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz), gp_Dir(xx, xy, xz));
  const gp_Dir &x = ax.XDirection();
  const gp_Dir &y = ax.YDirection();
  const gp_Dir &z = ax.Direction();
  double v[12] = {ox, oy, oz, x.X(), x.Y(), x.Z(), y.X(), y.Y(), y.Z(), z.X(), z.Y(), z.Z()};
  for (int i = 0; i < 12; ++i) out[i] = v[i];
}

// Note: in OCCT 7.8 GTransform of a B-spline face that carries a triangulation returns a face with no surface,
// only the old mesh, placed wrong when the body has a location. That face draws away from its edges and the next
// GTransform of it throws. The viewer meshes every body, so a meshed input is scaled from a copy without its mesh.
inline TopoDS_Shape bo_gtransform(const TopoDS_Shape &s, const gp_GTrsf &g) {
  bool meshed = false;
  for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More() && !meshed; ex.Next()) {
    TopLoc_Location loc;
    meshed = !BRep_Tool::Triangulation(TopoDS::Face(ex.Current()), loc).IsNull();
  }
  TopoDS_Shape src = meshed ? BRepBuilderAPI_Copy(s, true, false).Shape() : s;
  TopoDS_Shape out = BRepBuilderAPI_GTransform(src, g, true).Shape();
  BRepTools::Clean(out);
  return out;
}

inline BoShape bo_scaled(const TopoDS_Shape &s, double fx, double fy, double fz, double ax,
                         double ay, double az, bool uniform) {
  BO_GUARD(
      if (uniform) {
        gp_Trsf t;
        t.SetScale(gp_Pnt(ax, ay, az), fx);
        BRepBuilderAPI_Transform tr(s, t, true);
        TopoDS_Shape out = tr.Shape();
        BRepTools::Clean(out);
        return bo_own(out);
      }
      gp_GTrsf g;
      g.SetValue(1, 1, fx); g.SetValue(2, 2, fy); g.SetValue(3, 3, fz);
      g.SetValue(1, 4, ax * (1 - fx)); g.SetValue(2, 4, ay * (1 - fy)); g.SetValue(3, 4, az * (1 - fz));
      return bo_own(bo_gtransform(s, g));)
}

inline BoShape bo_mirrored(const TopoDS_Shape &s, double ox, double oy, double oz, double nx,
                           double ny, double nz) {
  BO_GUARD(gp_Trsf t; t.SetMirror(gp_Ax2(gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz)));
           BRepBuilderAPI_Copy copy(s);
           BRepBuilderAPI_Transform tr(copy.Shape(), t, true);
           return bo_own(tr.Shape());)
}

// --- primitives, centred on the origin as build123d aligns them -------------

inline BoShape bo_centred(const TopoDS_Shape &solid) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(solid, box, true, false);
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  gp_Trsf t;
  t.SetTranslation(gp_Vec(-(x0 + x1) / 2, -(y0 + y1) / 2, -(z0 + z1) / 2));
  TopoDS_Shape moved = solid.Moved(TopLoc_Location(t));
  BoShape c = bo_compound_new();
  bo_compound_add(*c, moved);
  return c;
}

inline BoShape bo_box(double l, double w, double h) {
  BO_GUARD(BRepPrimAPI_MakeBox mk(l, w, h); return bo_centred(mk.Shape());)
}

inline BoShape bo_cylinder(double r, double h) {
  BO_GUARD(BRepPrimAPI_MakeCylinder mk(gp_Ax2(), r, h, 2 * M_PI); return bo_centred(mk.Shape());)
}

inline BoShape bo_sphere(double r) {
  BO_GUARD(BRepPrimAPI_MakeSphere mk(gp_Ax2(), r, -M_PI / 2, M_PI / 2, 2 * M_PI);
           return bo_centred(mk.Shape());)
}

inline BoShape bo_cone(double r1, double r2, double h) {
  BO_GUARD(BRepPrimAPI_MakeCone mk(gp_Ax2(), r1, r2, h, 2 * M_PI); return bo_centred(mk.Shape());)
}

inline BoShape bo_torus(double big, double small) {
  BO_GUARD(BRepPrimAPI_MakeTorus mk(gp_Ax2(), big, small, 0, 2 * M_PI, 2 * M_PI);
           return bo_centred(mk.Shape());)
}

// --- booleans ---------------------------------------------------------------

inline TopoDS_Shape bo_unwrap(const TopoDS_Shape &s) {
  TopoDS_Shape cur = s;
  while (!cur.IsNull() && cur.ShapeType() == TopAbs_COMPOUND) {
    TopoDS_Iterator it(cur);
    if (!it.More()) break;
    TopoDS_Shape only = it.Value();
    it.Next();
    if (it.More()) break;
    cur = only;
  }
  return cur;
}

// A face of a solid without the INTERNAL edges a boolean left in it where an
// operand only touched the face along a line, as a blade whose flat side
// grazes a cylinder: the shell is still closed, but the line bounds just that
// one face and reads as an open edge. Edges in `keep`, lines the operands
// already carried such as an imprint's, stay. Null when nothing is dropped.
inline TopoDS_Face bo_face_without_internal(const TopoDS_Face &f, const TopTools_IndexedMapOfShape &keep) {
  auto drop = [&](const TopoDS_Shape &e) { return e.Orientation() == TopAbs_INTERNAL && !keep.Contains(e); };
  bool any = false;
  for (TopoDS_Iterator w(f, false, false); w.More() && !any; w.Next())
    for (TopoDS_Iterator e(w.Value(), false, false); e.More() && !any; e.Next()) any = drop(e.Value());
  if (!any) return TopoDS_Face();
  // Builder::Add composes a child with its parent's location and orientation,
  // so both copies are filled bare and get theirs back after.
  BRep_Builder bb;
  TopoDS_Shape out = f.EmptyCopied();
  out.Location(TopLoc_Location());
  out.Orientation(TopAbs_FORWARD);
  for (TopoDS_Iterator w(f, false, false); w.More(); w.Next()) {
    if (w.Value().ShapeType() != TopAbs_WIRE) {
      bb.Add(out, w.Value());
      continue;
    }
    TopoDS_Shape wire = w.Value().EmptyCopied();
    wire.Location(TopLoc_Location());
    wire.Orientation(TopAbs_FORWARD);
    int kept = 0;
    for (TopoDS_Iterator e(w.Value(), false, false); e.More(); e.Next()) {
      if (drop(e.Value())) continue;
      bb.Add(wire, e.Value());
      ++kept;
    }
    if (kept == 0) continue;
    wire.Closed(w.Value().Closed());
    wire.Location(w.Value().Location());
    wire.Orientation(w.Value().Orientation());
    bb.Add(out, wire);
  }
  out.Location(f.Location());
  out.Orientation(f.Orientation());
  return TopoDS::Face(out);
}

// The INTERNAL edges of every operand, which a boolean's result may keep.
inline TopTools_IndexedMapOfShape bo_internal_edges(const TopoDS_Shape &base, const TopTools_ListOfShape &tools) {
  TopTools_IndexedMapOfShape out;
  auto add = [&](const TopoDS_Shape &s) {
    for (TopExp_Explorer x(s, TopAbs_EDGE); x.More(); x.Next())
      if (x.Current().Orientation() == TopAbs_INTERNAL) out.Add(x.Current());
  };
  add(base);
  for (TopTools_ListOfShape::Iterator it(tools); it.More(); it.Next()) add(it.Value());
  return out;
}

inline TopoDS_Shape bo_drop_internal_edges(const TopoDS_Shape &s, const TopTools_IndexedMapOfShape &keep) {
  try {
    Handle(BRepTools_ReShape) re = new BRepTools_ReShape();
    bool changed = false;
    for (TopExp_Explorer so(s, TopAbs_SOLID); so.More(); so.Next())
      for (TopExp_Explorer fx(so.Current(), TopAbs_FACE); fx.More(); fx.Next()) {
        TopoDS_Face f = TopoDS::Face(fx.Current());
        if (re->IsRecorded(f)) continue;
        TopoDS_Face g = bo_face_without_internal(f, keep);
        if (g.IsNull()) continue;
        // ReShape matches faces regardless of orientation, so the replacement
        // is recorded for the face as it sits forward.
        f.Orientation(TopAbs_FORWARD);
        g.Orientation(TopAbs_FORWARD);
        re->Replace(f, g);
        changed = true;
      }
    if (!changed) return s;
    TopoDS_Shape out = re->Apply(s);
    return BRepCheck_Analyzer(out).IsValid() ? out : s;
  } catch (...) {
    return s;
  }
}

inline TopoDS_Shape bo_unify(const TopoDS_Shape &s, double linear = 0, double angular = 0) {
  ShapeUpgrade_UnifySameDomain up(s, true, true, true);
  up.AllowInternalEdges(false);
  if (linear > 0) up.SetLinearTolerance(linear);
  if (angular > 0) up.SetAngularTolerance(angular);
  try {
    fc_range();
    up.Build();
    return up.Shape();
  } catch (...) {
    return s;
  }
}

// Whether `r` is a volume the operation could give from these inputs. Only
// judged when every input is a solid with volume, else always true.
// `rel` is the slack as a fraction of the larger operand.
inline bool bo_volume_plausible(int kind, double a, const std::vector<double> &tools, double r, double rel = 1e-6) {
  if (!(a > 0)) return true;
  double sum = 0, most = a;
  for (double v : tools) {
    if (!(v > 0)) return true;
    sum += v;
    most = std::max(most, v);
  }
  double eps = rel * std::max(a, sum) + 1e-9;
  if (kind == 0) return r >= most - eps && r <= a + sum + eps;
  if (kind == 1) return r >= a - sum - eps && r <= a + eps && r >= -eps;
  return r >= -eps && r <= std::min(a, sum) + eps;
}

inline TopoDS_Shape bo_bool_run(const TopoDS_Shape &base, const TopTools_ListOfShape &tl, int kind, bool parallel,
                                double fuzzy);

// A cut only takes material away, so no vertex of its result lies outside the
// base. The kernel breaks that by handing back the body with the whole tool
// as one more solid or one more shell, and those sum to a volume a cut could
// have given. Only a result with more solids or shells than the base is asked,
// and of it only the vertices the base did not have. The base's box cannot
// stand in for the point in solid test, a freeform face's control points reach
// well past the face. The classifier calls a point a micron off such a face
// outside whatever its tolerance, so outside only counts with a real gap.
inline bool bo_cut_inside(const TopoDS_Shape &base, const TopoDS_Shape &result) {
  try {
    auto count = [](const TopoDS_Shape &s, TopAbs_ShapeEnum kind) {
      TopTools_IndexedMapOfShape map;
      TopExp::MapShapes(s, kind, map);
      return map.Extent();
    };
    TopTools_IndexedMapOfShape solids, had, verts;
    TopExp::MapShapes(base, TopAbs_SOLID, solids);
    if (solids.Extent() == 0) return true;
    if (count(result, TopAbs_SOLID) <= solids.Extent() && count(result, TopAbs_SHELL) <= count(base, TopAbs_SHELL))
      return true;
    TopExp::MapShapes(base, TopAbs_VERTEX, had);
    TopExp::MapShapes(result, TopAbs_VERTEX, verts);
    std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> where;
    for (int k = 1; k <= solids.Extent(); ++k)
      where.emplace_back(new BRepClass3d_SolidClassifier(solids(k)));
    for (int i = 1; i <= verts.Extent(); ++i) {
      if (had.Contains(verts(i))) continue;
      const TopoDS_Vertex &v = TopoDS::Vertex(verts(i));
      const gp_Pnt p = BRep_Tool::Pnt(v);
      const double tol = std::max(1e-3, BRep_Tool::Tolerance(v));
      bool held = false;
      for (size_t k = 0; k < where.size() && !held; ++k) {
        where[k]->Perform(p, tol);
        held = where[k]->State() != TopAbs_OUT;
      }
      if (held) continue;
      BRepExtrema_DistShapeShape gap(v, base);
      if (gap.IsDone() && gap.Value() > std::max(1e-2, tol)) return false;
    }
    return true;
  } catch (...) {
    return true;  // unmeasurable, so it does not get a vote
  }
}

// OCCT gets some coincident cylinders wrong with the operands one way round
// and right the other (a cut that grows the body, a common of negative
// volume), so an impossible result is redone with the operands swapped.
// A cut that reaches outside its base is impossible whatever its volume.
// `vols` is the base's signed volume then each tool's, when the caller has
// them already; empty means measure here. `out_vol` gets the answer's,
// `out_rung` the step that gave it (0 the result as handed in, 1 and 2 that
// result taken by a looser volume check, 3 the operands swapped, 4 a coarser
// fuzz) and `out_fuzz` the fuzz that step ran with.
inline TopoDS_Shape bo_checked(const TopoDS_Shape &result, const TopoDS_Shape &base, const TopTools_ListOfShape &tools,
                               int kind, bool parallel, double fuzzy, const std::vector<double> &vols = {},
                               double *out_vol = nullptr, int32_t *out_rung = nullptr, double *out_fuzz = nullptr) {
  auto rung = [&](int32_t n) {
    if (out_rung) *out_rung = n;
  };
  rung(0);
  if (out_fuzz) *out_fuzz = fuzzy;
  bool known = vols.size() == (size_t)tools.Extent() + 1;
  double a = known ? vols[0] : bo_volume(base);
  std::vector<double> tv;
  if (known)
    tv.assign(vols.begin() + 1, vols.end());
  else
    for (TopTools_ListOfShape::Iterator it(tools); it.More(); it.Next()) tv.push_back(bo_volume(it.Value()));
  double r = bo_volume(result);
  if (out_vol) *out_vol = r;
  double sum = 0;
  for (double v : tv) sum += v;
  bool ok = bo_volume_plausible(kind, a, tv, r);
  // A fuse that added nothing is only right when the tools were inside.
  if (ok && kind == 0 && a > 0 && sum > 0 && r < a + 1e-6 * (a + sum) + 1e-9) {
    BRepAlgoAPI_Common inside;
    TopTools_ListOfShape objs;
    objs.Append(base);
    inside.SetArguments(tools);
    inside.SetTools(objs);
    inside.SetRunParallel(parallel);
    if (fuzzy > 0) inside.SetFuzzyValue(fuzzy);
    inside.Build(fc_range());
    ok = inside.IsDone() && bo_volume(inside.Shape()) > sum - 1e-6 * (a + sum) - 1e-9;
  }
  auto contained = [&](const TopoDS_Shape &s) { return kind != 1 || !(a > 0) || bo_cut_inside(base, s); };
  bool held = contained(result);
  if (ok && held) return result;
  BOPAlgo_BOP bop;
  for (TopTools_ListOfShape::Iterator it(tools); it.More(); it.Next()) bop.AddArgument(it.Value());
  bop.AddTool(base);
  bop.SetOperation(kind == 0 ? BOPAlgo_FUSE : kind == 1 ? BOPAlgo_CUT21 : BOPAlgo_COMMON);
  bop.SetRunParallel(parallel);
  if (fuzzy > 0) bop.SetFuzzyValue(fuzzy);
  bop.Perform(fc_range());
  auto good = [&](double v) { return bo_volume_plausible(kind, a, tv, v) && !(kind == 0 && v <= r); };
  if (!bop.HasErrors()) {
    double r2 = bo_volume(bop.Shape());
    if (good(r2) && contained(bop.Shape())) {
      if (out_vol) *out_vol = r2;
      rung(3);
      return bop.Shape();
    }
  }
  // A result that reaches outside is the kernel losing an intersection, which
  // the retries below have not been seen to find again, and each is one more
  // boolean on a body where one can take most of the stall clock.
  if (!held) throw std::runtime_error("BOPAlgo_ImpossibleResult");
  // Volume integration of freeform faces is only good to about 1e-4 of the
  // body, so a result that misses by less than that is taken as it is, and an
  // inside out one is righted later by bo_unify_body.
  const double loose = 1e-3;
  if (bo_volume_plausible(kind, a, tv, r, loose) || bo_volume_plausible(kind, a, tv, -r, loose)) {
    rung(1);
    return result;
  }
  // On a lofted freeform face the quick integration can miss by a percent, so
  // nothing is called impossible until every operand is measured closely.
  const double close = 1e-5;
  a = bo_volume_precise(base);
  tv.clear();
  for (TopTools_ListOfShape::Iterator it(tools); it.More(); it.Next()) tv.push_back(bo_volume_precise(it.Value()));
  double rp = bo_volume_precise(result);
  if (bo_volume_plausible(kind, a, tv, rp, close) || bo_volume_plausible(kind, a, tv, -rp, close)) {
    if (out_vol) *out_vol = rp;
    rung(2);
    return result;
  }
  // Grossly impossible, as a chute cut into a scaled-sphere bowl that dropped
  // the bowl face and came back an open shell: a coarser fuzz often gets past
  // the grazing contact behind it, and otherwise there is no body to give.
  for (double f : {std::max(1e-5, 10 * fuzzy), 1e-4}) {
    if (f <= fuzzy) continue;
    try {
      TopoDS_Shape s = bo_bool_run(base, tools, kind, parallel, f);
      double r3 = bo_volume_precise(s);
      bool changed = kind != 1 || r3 < a * (1 - 1e-6);
      if (changed && bo_volume_plausible(kind, a, tv, r3, close) && !(kind == 0 && r3 <= rp) && contained(s)) {
        if (out_vol) *out_vol = r3;
        rung(4);
        if (out_fuzz) *out_fuzz = f;
        return s;
      }
    } catch (...) {
    }
  }
  throw std::runtime_error("BOPAlgo_ImpossibleResult");
}

inline TopTools_ListOfShape bo_tool_list(const TopoDS_Shape &tools) {
  TopTools_ListOfShape tl;
  for (TopoDS_Iterator it(tools); it.More(); it.Next()) tl.Append(it.Value());
  return tl;
}

inline TopoDS_Shape bo_bool_run(const TopoDS_Shape &base, const TopTools_ListOfShape &tl, int kind, bool parallel,
                                double fuzzy) {
  TopTools_ListOfShape args;
  args.Append(base);
  std::unique_ptr<BRepAlgoAPI_BooleanOperation> op;
  if (kind == 0) op.reset(new BRepAlgoAPI_Fuse());
  else if (kind == 1) op.reset(new BRepAlgoAPI_Cut());
  else op.reset(new BRepAlgoAPI_Common());
  op->SetArguments(args);
  op->SetTools(tl);
  op->SetRunParallel(parallel);
  if (fuzzy > 0) op->SetFuzzyValue(fuzzy);
  op->Build(fc_range());
  if (!op->IsDone()) throw std::runtime_error("StdFail_NotDone");
  return op->Shape();
}

// kind 0 fuse, 1 cut, 2 common. `tools` is a compound whose children are the
// tool list. `parallel` true with no fuzz is build123d's operator; false with a
// fuzz is booleans.py `_serial_bool`.
// `out_rung` and `out_fuzz` as `bo_checked` gives them.
inline BoShape bo_boolean_rung(const TopoDS_Shape &base, const TopoDS_Shape &tools, int kind, bool parallel,
                               double fuzzy, bool unwrap, int32_t &out_rung, double &out_fuzz) {
  BO_GUARD(
      TopTools_ListOfShape tl = bo_tool_list(tools);
      TopoDS_Shape out = bo_checked(bo_bool_run(base, tl, kind, parallel, fuzzy), base, tl, kind, parallel, fuzzy, {},
                                    nullptr, &out_rung, &out_fuzz);
      out = bo_unify(bo_drop_internal_edges(out, bo_internal_edges(base, tl)));
      if (unwrap) out = bo_unwrap(out);
      return bo_own(out);)
}

inline BoShape bo_boolean(const TopoDS_Shape &base, const TopoDS_Shape &tools, int kind, bool parallel, double fuzzy,
                          bool unwrap) {
  int32_t rung = 0;
  double used = fuzzy;
  return bo_boolean_rung(base, tools, kind, parallel, fuzzy, unwrap, rung, used);
}

// bo_boolean's steps one at a time, so each can be timed and a caller that
// knows the operand volumes can hand them over.
inline BoShape bo_bool_build(const TopoDS_Shape &base, const TopoDS_Shape &tools, int kind, bool parallel,
                             double fuzzy) {
  BO_GUARD(return bo_own(bo_bool_run(base, bo_tool_list(tools), kind, parallel, fuzzy));)
}

inline BoShape bo_bool_check(const TopoDS_Shape &result, const TopoDS_Shape &base, const TopoDS_Shape &tools,
                             int kind, bool parallel, double fuzzy, rust::Slice<const double> vols,
                             double &out_vol, int32_t &out_rung, double &out_fuzz) {
  BO_GUARD(std::vector<double> v(vols.begin(), vols.end()); TopTools_ListOfShape tl = bo_tool_list(tools);
           TopoDS_Shape out = bo_checked(result, base, tl, kind, parallel, fuzzy, v, &out_vol, &out_rung, &out_fuzz);
           return bo_own(bo_drop_internal_edges(out, bo_internal_edges(base, tl)));)
}

inline BoShape bo_clean(const TopoDS_Shape &s) { BO_GUARD(return bo_own(bo_unify(s));) }

inline BoShape bo_unwrap_compound(const TopoDS_Shape &s) { return bo_own(bo_unwrap(s)); }

// A solid under a millionth of the largest one that does not touch it is
// boolean residue. shape_util.py `_drop_debris` used 0.1%, which also threw
// away real pieces a cut severed, like the tip of a thin spike on a big body.
inline BoShape bo_drop_debris(const TopoDS_Shape &shape) {
  try {
    TopTools_IndexedMapOfShape map;
    TopExp::MapShapes(shape, TopAbs_SOLID, map);
    if (map.Extent() < 2) return bo_own(shape);
    std::vector<std::pair<double, TopoDS_Shape>> parts;
    for (int i = 1; i <= map.Extent(); ++i)
      parts.push_back({std::abs(bo_volume(map.FindKey(i))), map.FindKey(i)});
    std::stable_sort(parts.begin(), parts.end(),
                     [](const auto &a, const auto &b) { return a.first > b.first; });
    const TopoDS_Shape &main = parts[0].second;
    double mainVol = parts[0].first;
    std::vector<TopoDS_Shape> kept{main};
    for (size_t i = 1; i < parts.size(); ++i) {
      bool tiny = parts[i].first < 1e-6 * mainVol;
      if (tiny) {
        BRepExtrema_DistShapeShape d(parts[i].second, main);
        if (d.Value() > 1e-7) continue;
      }
      kept.push_back(parts[i].second);
    }
    if (kept.size() == parts.size()) return bo_own(shape);
    if (kept.size() == 1) return bo_own(kept[0]);
    BoShape c = bo_compound_new();
    for (auto &k : kept) bo_compound_add(*c, k);
    return c;
  } catch (...) {
    return bo_own(shape);
  }
}

// Does `outer` reach everywhere `inner` does? Control-point boxes on both
// sides, with a 1% slack on the span, so a recut face whose poles moved does
// not vote; a constituent the fuse dropped is out by its whole length.
inline bool bo_box_covers(const TopoDS_Shape &outer, const TopoDS_Shape &inner) {
  Bnd_Box a, b;
  try {
    BRepBndLib::Add(outer, a);
    BRepBndLib::Add(inner, b);
  } catch (...) {
    return true;  // unmeasurable, so it does not get a vote
  }
  if (a.IsVoid() || b.IsVoid()) return true;
  double ax0, ay0, az0, ax1, ay1, az1, bx0, by0, bz0, bx1, by1, bz1;
  a.Get(ax0, ay0, az0, ax1, ay1, az1);
  b.Get(bx0, by0, bz0, bx1, by1, bz1);
  double span = std::max({bx1 - bx0, by1 - by0, bz1 - bz0});
  double slack = std::max(1e-6, 0.01 * span);
  const double lo_a[3] = {ax0, ay0, az0}, hi_a[3] = {ax1, ay1, az1};
  const double lo_b[3] = {bx0, by0, bz0}, hi_b[3] = {bx1, by1, bz1};
  for (int i = 0; i < 3; ++i)
    if (lo_a[i] > lo_b[i] + slack || hi_a[i] < hi_b[i] - slack) return false;
  return true;
}

// shape_util.py `_unify_body`: right inside-out solids, fuse the glued pieces
// into one, keep the result only when it is valid and its volume plausible.
// `known` is the shape's signed volume when the caller has it, NaN when not.
inline BoShape bo_unify_body_known(const TopoDS_Shape &shape, double known) {
  try {
    TopTools_IndexedMapOfShape map;
    TopExp::MapShapes(shape, TopAbs_SOLID, map);
    if (map.Extent() == 0) return bo_own(shape);
    std::vector<TopoDS_Shape> solids;
    std::vector<double> vols;
    // One solid's volume is the whole shape's, so a positive one the caller
    // measured already answers the only question asked of it.
    if (map.Extent() == 1 && known > 1e-6) return bo_own(shape);
    for (int i = 1; i <= map.Extent(); ++i) {
      solids.push_back(map.FindKey(i));
      vols.push_back(bo_volume(map.FindKey(i)));
    }
    if (solids.size() == 1 && vols[0] >= 0) return bo_own(shape);
    std::vector<TopoDS_Shape> fixed;
    for (auto &s : solids) {
      ShapeFix_Solid fx(TopoDS::Solid(s));
      fx.Perform();
      TopoDS_Shape out = fx.Solid();
      fixed.push_back(out.IsNull() ? s : out);
    }
    TopoDS_Shape merged;
    if (fixed.size() == 1) {
      merged = fixed[0];
    } else {
      TopTools_ListOfShape args, tools;
      args.Append(fixed[0]);
      for (size_t i = 1; i < fixed.size(); ++i) tools.Append(fixed[i]);
      BRepAlgoAPI_Fuse op;
      op.SetArguments(args);
      op.SetTools(tools);
      op.Build(fc_range());
      if (!op.IsDone()) return bo_own(shape);
      try {
        op.SimplifyResult();
      } catch (...) {
      }
      merged = op.Shape();
      if (merged.IsNull()) return bo_own(shape);
    }
    BoShape cleaned = bo_drop_debris(merged);
    double hi = 0, lo = 0;
    for (double v : vols) {
      hi += std::abs(v);
      lo = std::max(lo, std::abs(v));
    }
    double tol = std::max(1.0, 0.01 * hi);
    double after = bo_volume(*cleaned);
    int nAfter = bo_count(*cleaned, 0);
    bool valid = BRepCheck_Analyzer(*cleaned).IsValid();
    // The volume bracket alone cannot see a fuse that DROPPED a constituent:
    // the result is then exactly the largest one, and `lo` is the largest one.
    // Measured on two tangent swept tubes, OCCT 7.8.1 returned the bigger tube
    // alone from the inner fuse and the bracket passed it, so the body lost the
    // smaller tube with nothing said. A union reaches everywhere its
    // constituents do, so their box is the check the bracket is missing.
    bool covers = bo_box_covers(*cleaned, shape);
    bool ok = valid && covers && nAfter >= 1 && nAfter <= (int)solids.size() && lo - tol <= after &&
              after <= hi + tol && after > 0;
    return ok ? std::move(cleaned) : bo_own(shape);
  } catch (...) {
    return bo_own(shape);
  }
}

inline BoShape bo_merge_faces(const TopoDS_Shape &shape, double linear, double angular) {
  return bo_own(bo_unify(shape, linear, angular));
}

inline BoShape bo_unify_body(const TopoDS_Shape &shape) { return bo_unify_body_known(shape, std::nan("")); }

// --- sketch curves and faces, in the sketch's local XY ----------------------

inline BoShape bo_edge_line(double x1, double y1, double x2, double y2) {
  BO_GUARD(BRepBuilderAPI_MakeEdge mk(gp_Pnt(x1, y1, 0), gp_Pnt(x2, y2, 0));
           return bo_own(mk.Edge());)
}

inline BoShape bo_edge_arc3(double x1, double y1, double mx, double my, double x2, double y2) {
  BO_GUARD(GC_MakeArcOfCircle arc(gp_Pnt(x1, y1, 0), gp_Pnt(mx, my, 0), gp_Pnt(x2, y2, 0));
           BRepBuilderAPI_MakeEdge mk(arc.Value());
           return bo_own(mk.Edge());)
}

inline BoShape bo_edge_circle(double cx, double cy, double r) {
  BO_GUARD(gp_Circ c(gp_Ax2(), r); BRepBuilderAPI_MakeEdge mk(c);
           gp_Trsf t; t.SetTranslation(gp_Vec(cx, cy, 0));
           return bo_own(mk.Edge().Moved(TopLoc_Location(t)));)
}

// Edge.make_ellipse, then Rot(0, 0, angle) and Pos(cx, cy) as locations.
inline BoShape bo_edge_ellipse(double cx, double cy, double rx, double ry, double angle) {
  BO_GUARD(
      gp_Ax2 ax;
      gp_Elips el;
      if (ry > rx) {
        el = gp_Elips(ax, ry, rx).Rotated(gp_Ax1(gp_Pnt(), gp_Dir(0, 0, 1)), M_PI / 2);
      } else {
        el = gp_Elips(ax, rx, ry);
      }
      BRepBuilderAPI_MakeEdge mk(el);
      TopoDS_Shape e = mk.Edge();
      if (angle != 0) e = e.Moved(TopLoc_Location(bo_euler(0, 0, angle)));
      gp_Trsf t; t.SetTranslation(gp_Vec(cx, cy, 0));
      return bo_own(e.Moved(TopLoc_Location(t)));)
}

inline BoShape bo_edge_spline(rust::Slice<const double> xy) {
  BO_GUARD(
      int n = (int)(xy.size() / 2);
      Handle(TColgp_HArray1OfPnt) pts = new TColgp_HArray1OfPnt(1, n);
      for (int i = 0; i < n; ++i) pts->SetValue(i + 1, gp_Pnt(xy[2 * i], xy[2 * i + 1], 0));
      GeomAPI_Interpolate ip(pts, false, 1e-6);
      ip.Perform();
      if (!ip.IsDone()) throw std::runtime_error("B-spline interpolation failed");
      BRepBuilderAPI_MakeEdge mk(ip.Curve());
      return bo_own(mk.Edge());)
}

// Poles, distinct knots and their multiplicities come from Rust, which owns the
// knot rule (fundacad-geom kernel::edge_bspline).
inline TopoDS_Edge bo_bspline_edge_(rust::Slice<const double> xy, rust::Slice<const double> knots,
                                    rust::Slice<const int32_t> mults, int32_t degree, bool periodic) {
  const int n = (int)(xy.size() / 2);
  const int m = (int)knots.size();
  if (n < 2 || m < 2 || (int)mults.size() != m) throw std::runtime_error("B-spline needs poles and knots");
  TColgp_Array1OfPnt poles(1, n);
  for (int i = 0; i < n; ++i) poles.SetValue(i + 1, gp_Pnt(xy[2 * i], xy[2 * i + 1], 0));
  TColStd_Array1OfReal k(1, m);
  TColStd_Array1OfInteger mu(1, m);
  for (int i = 0; i < m; ++i) {
    k.SetValue(i + 1, knots[i]);
    mu.SetValue(i + 1, mults[i]);
  }
  Handle(Geom_BSplineCurve) c = new Geom_BSplineCurve(poles, k, mu, degree, periodic);
  BRepBuilderAPI_MakeEdge mk(c);
  return mk.Edge();
}

inline BoShape bo_edge_bspline(rust::Slice<const double> xy, rust::Slice<const double> knots,
                               rust::Slice<const int32_t> mults, int32_t degree, bool periodic) {
  BO_GUARD(return bo_own(bo_bspline_edge_(xy, knots, mults, degree, periodic));)
}

// A bicubic face over `spans` by `spans` even pieces, clamped at its ends. `spans + 3` poles each way, the
// first direction runs fastest.
inline BoShape bo_face_bicubic(rust::Slice<const double> xyz, int32_t spans) {
  BO_GUARD(
      const int n = spans + 3;
      if (spans < 1 || (int)xyz.size() != 3 * n * n) throw std::runtime_error("a bicubic face needs its poles");
      TColgp_Array2OfPnt poles(1, n, 1, n);
      for (int v = 0; v < n; ++v)
        for (int u = 0; u < n; ++u) {
          const int i = 3 * (v * n + u);
          poles.SetValue(u + 1, v + 1, gp_Pnt(xyz[i], xyz[i + 1], xyz[i + 2]));
        }
      TColStd_Array1OfReal knots(1, spans + 1);
      TColStd_Array1OfInteger mults(1, spans + 1);
      for (int i = 0; i <= spans; ++i) {
        knots.SetValue(i + 1, (double)i / spans);
        mults.SetValue(i + 1, i == 0 || i == spans ? 4 : 1);
      }
      Handle(Geom_BSplineSurface) s = new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
      BRepBuilderAPI_MakeFace mk(s, Precision::Confusion());
      return bo_own(mk.Face());)
}

// The point at parameter `t` of an edge's curve, and its parameter range.
inline bool bo_edge_eval(const TopoDS_Shape &e, double t, rust::Slice<double> out) {
  if (e.IsNull() || e.ShapeType() != TopAbs_EDGE || out.size() < 5) return false;
  BRepAdaptor_Curve c(TopoDS::Edge(e));
  const gp_Pnt p = c.Value(t);
  out[0] = p.X();
  out[1] = p.Y();
  out[2] = p.Z();
  out[3] = c.FirstParameter();
  out[4] = c.LastParameter();
  return true;
}

// Face.make_rect, rotated by `angle` degrees about Z, then moved to (x, y).
inline BoShape bo_face_rect(double x, double y, double w, double h, double angle) {
  BO_GUARD(
      BRepBuilderAPI_MakeFace mk(gp_Pln(gp_Ax3()), -w / 2, w / 2, -h / 2, h / 2);
      TopoDS_Shape f = mk.Face();
      if (angle != 0) f = f.Moved(TopLoc_Location(bo_euler(0, 0, angle)));
      gp_Trsf t; t.SetTranslation(gp_Vec(x, y, 0));
      return bo_own(f.Moved(TopLoc_Location(t)));)
}

// ShapeAnalysis_FreeBounds::ConnectEdgesToWires, as build123d `Wire.combine`.
inline BoShapes bo_wires_from_edges(const TopoDS_Shape &edges, double tol) {
  BO_GUARD(
      Handle(TopTools_HSequenceOfShape) in = new TopTools_HSequenceOfShape();
      Handle(TopTools_HSequenceOfShape) out = new TopTools_HSequenceOfShape();
      for (TopExp_Explorer ex(edges, TopAbs_EDGE); ex.More(); ex.Next()) in->Append(ex.Current());
      ShapeAnalysis_FreeBounds::ConnectEdgesToWires(in, tol, false, out);
      BoShapes v(new std::vector<TopoDS_Shape>());
      for (int i = 1; i <= out->Length(); ++i) v->push_back(out->Value(i));
      return v;)
}

inline bool bo_wire_closed(const TopoDS_Shape &w) {
  if (w.IsNull()) return false;
  return BRep_Tool::IsClosed(w);
}

inline BoShape bo_wire_from_edge(const TopoDS_Shape &e) {
  BO_GUARD(BRepBuilderAPI_MakeWire mk(TopoDS::Edge(e)); return bo_own(mk.Wire());)
}

// build123d `_make_topods_face_from_wires` for a single outer wire.
inline BoShape bo_face_from_wire(const TopoDS_Shape &wire) {
  BO_GUARD(
      if (!BRepLib_FindSurface(wire, -1, true).Found())
        throw std::runtime_error("Cannot build face(s): wires not planar");
      ShapeFix_Shape sfs(wire);
      sfs.Perform();
      TopoDS_Wire w = TopoDS::Wire(sfs.Shape());
      BRepBuilderAPI_MakeFace mk(w, true);
      mk.Build();
      if (!mk.IsDone()) throw std::runtime_error("Cannot build face(s)");
      ShapeFix_Face sff(mk.Face());
      sff.FixOrientation();
      sff.Perform();
      return bo_own(sff.Result());)
}

inline bool bo_face_normal_mid(const TopoDS_Shape &f, rust::Slice<double> out) {
  try {
    TopoDS_Face face = TopoDS::Face(f);
    if (BRep_Tool::Surface(face).IsNull()) return false;
    double u0, u1, v0, v1;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    gp_Pnt p;
    gp_Vec n;
    BRepGProp_Face(face).Normal(0.5 * (u0 + u1), 0.5 * (v0 + v1), p, n);
    if (n.Magnitude() < 1e-300) return false;
    n.Normalize();
    out[0] = n.X(); out[1] = n.Y(); out[2] = n.Z();
    return true;
  } catch (...) {
    return false;
  }
}

inline BoShape bo_reversed(const TopoDS_Shape &s) { return bo_own(s.Reversed()); }

// sketch_build.py `_subdivide_faces`: split a padded cover by every edge and
// keep the enclosed cells, in local coordinates.
inline BoShapes bo_subdivide(const TopoDS_Shape &edges) {
  BoShapes cells(new std::vector<TopoDS_Shape>());
  try {
    Bnd_Box all;
    bool any = false;
    for (TopoDS_Iterator it(edges); it.More(); it.Next()) {
      Bnd_Box b;
      BRepBndLib::AddOptimal(it.Value(), b, true, false);
      if (b.IsVoid()) continue;
      all.Add(b);
      any = true;
    }
    if (!any) return cells;
    double x0, y0, z0, x1, y1, z1;
    all.Get(x0, y0, z0, x1, y1, z1);
    double sx = x1 - x0, sy = y1 - y0;
    double pad = (sx + sy) * 0.1 + 1.0;
    double cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
    double w = sx + 2 * pad, h = sy + 2 * pad;
    BoShape cover = bo_face_rect(cx, cy, w, h, 0);

    BOPAlgo_Splitter sp;
    TopTools_ListOfShape args, tools;
    args.Append(*cover);
    for (TopoDS_Iterator it(edges); it.More(); it.Next()) tools.Append(it.Value());
    sp.SetArguments(args);
    sp.SetTools(tools);
    sp.Perform(fc_range());
    TopoDS_Shape res = sp.Shape();
    double bx0 = cx - w / 2, bx1 = cx + w / 2, by0 = cy - h / 2, by1 = cy + h / 2;
    for (TopExp_Explorer ex(res, TopAbs_FACE); ex.More(); ex.Next()) {
      bool onCover = false;
      TopTools_IndexedMapOfShape verts;
      TopExp::MapShapes(ex.Current(), TopAbs_VERTEX, verts);
      for (int i = 1; i <= verts.Extent() && !onCover; ++i) {
        gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(verts.FindKey(i)));
        if (std::abs(p.X() - bx0) < 1e-6 || std::abs(p.X() - bx1) < 1e-6 ||
            std::abs(p.Y() - by0) < 1e-6 || std::abs(p.Y() - by1) < 1e-6)
          onCover = true;
      }
      if (!onCover) cells->push_back(ex.Current());
    }
    return cells;
  } catch (...) {
    cells->clear();
    return cells;
  }
}

// The model edges in a sketch plane that bound material coplanar with it, each cut
// where that material starts or stops. One body's outline inside another's
// coplanar face, a stretch of edge shared with the next face, or a revolve's seam
// bounds nothing, and would otherwise cut a profile along a line that means
// nothing. `limit`, unless void, bounds the faces looked at.
inline std::vector<TopoDS_Shape> profile_cut_edges(const TopoDS_Shape &shapes, const gp_Pnt &o,
                                                   const gp_Dir &n, double tol, const Bnd_Box &limit) {
  std::vector<TopoDS_Shape> kept;
  std::vector<std::pair<TopoDS_Face, Bnd_Box>> support;
  for (TopoDS_Iterator bi(shapes); bi.More(); bi.Next()) {
    for (TopExp_Explorer fx(bi.Value(), TopAbs_FACE); fx.More(); fx.Next()) {
      const TopoDS_Face &fc = TopoDS::Face(fx.Current());
      BRepAdaptor_Surface sa(fc, false);
      if (sa.GetType() != GeomAbs_Plane) continue;
      gp_Pln pl = sa.Plane();
      if (std::abs(pl.Axis().Direction().Dot(n)) < 1.0 - 1e-9) continue;
      if (std::abs(gp_Vec(o, pl.Location()).Dot(gp_Vec(n))) > tol) continue;
      Bnd_Box fb;
      BRepBndLib::Add(fc, fb, false);
      if (fb.IsVoid() || (!limit.IsVoid() && limit.IsOut(fb))) continue;
      support.push_back({fc, fb});
    }
  }
  if (support.empty()) return kept;
  TopTools_IndexedMapOfShape edges;
  for (auto &f : support) TopExp::MapShapes(f.first, TopAbs_EDGE, edges);
  TopTools_IndexedMapOfShape pieces;
  if (support.size() > 1) {
    BOPAlgo_Builder gf;
    for (int i = 1; i <= edges.Extent(); ++i) gf.AddArgument(edges.FindKey(i));
    gf.Perform(fc_range());
    if (!gf.HasErrors()) TopExp::MapShapes(gf.Shape(), TopAbs_EDGE, pieces);
  }
  if (pieces.IsEmpty()) pieces = edges;
  auto covered = [&](const gp_Pnt &q) {
    for (auto &f : support) {
      if (f.second.IsOut(q)) continue;
      if (BRepClass_FaceClassifier(f.first, q, tol).State() == TopAbs_IN) return true;
    }
    return false;
  };
  gp_Vec nv(n);
  double step = 4 * tol;
  for (int i = 1; i <= pieces.Extent(); ++i) {
    const TopoDS_Edge &e = TopoDS::Edge(pieces.FindKey(i));
    if (BRep_Tool::Degenerated(e)) continue;
    BRepAdaptor_Curve cv(e);
    gp_Pnt p;
    gp_Vec t;
    cv.D1((cv.FirstParameter() + cv.LastParameter()) / 2, p, t);
    gp_Vec w = nv.Crossed(t);
    if (w.Magnitude() < 1e-12) continue;
    w.Normalize();
    if (covered(p.Translated(w * step)) != covered(p.Translated(w * -step))) kept.push_back(e);
  }
  return kept;
}

inline double profile_cut_tol(double modelScale) {
  return std::max(1e-5, (modelScale > 0 ? modelScale : 0.0) * 1e-4);
}

// face_footprint.py `split_profile_cells`: cut located cells along the model
// edges of profile_cut_edges, merging what lies within `fuzz` (fundacad-geom
// kernel::sketch_fuzz).
inline BoShapes bo_split_profile_cells(const TopoDS_Shape &cells, double ox, double oy, double oz,
                                       double nx, double ny, double nz, const TopoDS_Shape &shapes,
                                       double modelScale, double fuzz) {
  BoShapes out(new std::vector<TopoDS_Shape>());
  std::vector<TopoDS_Shape> in;
  for (TopoDS_Iterator it(cells); it.More(); it.Next()) in.push_back(it.Value());
  for (auto &c : in) out->push_back(c);
  if (in.empty()) return out;
  try {
    double tol = profile_cut_tol(modelScale);
    Bnd_Box reach;
    for (auto &c : in) {
      Bnd_Box b;
      BRepBndLib::AddOptimal(c, b, true, false);
      if (!b.IsVoid()) reach.Add(b);
    }
    if (!reach.IsVoid()) reach.Enlarge(8 * tol);
    TopTools_ListOfShape tools;
    for (auto &e : profile_cut_edges(shapes, gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz), tol, reach)) {
      Bnd_Box eb;
      BRepBndLib::Add(e, eb, false);
      if (reach.IsVoid() || !reach.IsOut(eb)) tools.Append(e);
    }
    if (tools.IsEmpty()) return out;
    BOPAlgo_Splitter sp;
    TopTools_ListOfShape args;
    for (auto &c : in) args.Append(c);
    sp.SetArguments(args);
    sp.SetTools(tools);
    if (fuzz > 0) sp.SetFuzzyValue(fuzz);
    sp.Perform(fc_range());
    if (sp.HasErrors()) return out;
    std::vector<TopoDS_Shape> split;
    for (TopExp_Explorer ex(sp.Shape(), TopAbs_FACE); ex.More(); ex.Next()) split.push_back(ex.Current());
    if (split.empty()) return out;
    double before = 0, after = 0;
    for (auto &c : in) before += bo_area(c);
    for (auto &c : split) after += bo_area(c);
    if (after < before - std::max(1e-9, before * 1e-6)) return out;
    out->clear();
    for (auto &c : split) out->push_back(c);
    return out;
  } catch (...) {
    return out;
  }
}

// profile_cut_edges as polylines within `deflection`, each followed by a NaN
// triple, for the sketch overlay to split its areas exactly where a consuming
// feature will. `reach`, xyz triples, bounds it to the edges reaching their box
// the way bo_split_profile_cells bounds to its cells; empty is the whole plane.
inline bool bo_profile_cuts(const TopoDS_Shape &shapes, double ox, double oy, double oz, double nx,
                            double ny, double nz, double modelScale, double deflection,
                            rust::Slice<const double> reach, rust::Vec<double> &out) {
  try {
    double tol = profile_cut_tol(modelScale);
    Bnd_Box limit;
    for (size_t i = 0; i + 2 < reach.size(); i += 3) limit.Add(gp_Pnt(reach[i], reach[i + 1], reach[i + 2]));
    if (!limit.IsVoid()) limit.Enlarge(8 * tol);
    for (auto &s : profile_cut_edges(shapes, gp_Pnt(ox, oy, oz), gp_Dir(nx, ny, nz), tol, limit)) {
      if (!limit.IsVoid()) {
        Bnd_Box eb;
        BRepBndLib::Add(s, eb, false);
        if (limit.IsOut(eb)) continue;
      }
      BRepAdaptor_Curve c(TopoDS::Edge(s));
      if (c.GetType() == GeomAbs_Line) {
        for (double t : {c.FirstParameter(), c.LastParameter()}) {
          gp_Pnt p = c.Value(t);
          out.push_back(p.X());
          out.push_back(p.Y());
          out.push_back(p.Z());
        }
      } else {
        GCPnts_QuasiUniformDeflection pts(c, deflection);
        if (!pts.IsDone() || pts.NbPoints() < 2) return false;
        for (int i = 1; i <= pts.NbPoints(); ++i) {
          gp_Pnt p = pts.Value(i);
          out.push_back(p.X());
          out.push_back(p.Y());
          out.push_back(p.Z());
        }
      }
      for (int k = 0; k < 3; ++k) out.push_back(std::numeric_limits<double>::quiet_NaN());
    }
    return true;
  } catch (...) {
    return false;
  }
}

// build123d `Face.is_inside`: on the face within `tol`.
inline bool bo_face_contains(const TopoDS_Shape &face, double x, double y, double z, double tol) {
  try {
    BRepClass3d_SolidClassifier sc(face);
    sc.Perform(gp_Pnt(x, y, z), tol);
    return sc.IsOnAFace();
  } catch (...) {
    return false;
  }
}

inline bool bo_face_is_planar(const TopoDS_Shape &f) {
  try {
    Handle(Geom_Surface) s = BRep_Tool::Surface(TopoDS::Face(f));
    return !s.IsNull() && GeomLib_IsPlanarSurface(s, 1e-6).IsPlanar();
  } catch (...) {
    return false;
  }
}

// Plane(face).z_dir: the normal where the origin projects onto the surface.
inline bool bo_face_plane_normal(const TopoDS_Shape &f, rust::Slice<double> out) {
  try {
    TopoDS_Face face = TopoDS::Face(f);
    if (BRep_Tool::Surface(face).IsNull()) return false;
    GeomAPI_ProjectPointOnSurf proj(gp_Pnt(0, 0, 0), BRep_Tool::Surface(face));
    double u, v;
    proj.LowerDistanceParameters(u, v);
    gp_Pnt p;
    gp_Vec n;
    BRepGProp_Face(face).Normal(u, v, p, n);
    if (n.Magnitude() < 1e-300) return false;
    n.Normalize();
    out[0] = n.X(); out[1] = n.Y(); out[2] = n.Z();
    return true;
  } catch (...) {
    return false;
  }
}

inline BoShape bo_prism(const TopoDS_Shape &face, double dx, double dy, double dz) {
  BO_GUARD(
      BRepPrimAPI_MakePrism mk(face, gp_Vec(dx, dy, dz));
      TopoDS_Shape s = mk.Shape();
      if (s.ShapeType() == TopAbs_COMPSOLID) {
        BoShape c = bo_compound_new();
        for (TopExp_Explorer ex(s, TopAbs_SOLID); ex.More(); ex.Next()) bo_compound_add(*c, ex.Current());
        return c;
      }
      return bo_own(s);)
}

inline TopoDS_Wire bo_offset_wire(const TopoDS_Wire &w, double d) {
  BRepOffsetAPI_MakeOffset mk;
  mk.Init(GeomAbs_Intersection);
  TopTools_IndexedMapOfShape em;
  TopExp::MapShapes(w, TopAbs_EDGE, em);
  if (em.Extent() == 1) {
    TopoDS_Edge e = TopoDS::Edge(em.FindKey(1));
    double f, l;
    Handle(Geom_Curve) c = BRep_Tool::Curve(e, f, l);
    double m = f + (l - f) * 0.5;
    BRepBuilderAPI_MakeWire mw(BRepBuilderAPI_MakeEdge(c, f, m).Edge(), BRepBuilderAPI_MakeEdge(c, m, l).Edge());
    mk.AddWire(mw.Wire());
  } else {
    mk.AddWire(w);
  }
  mk.Perform(d);
  TopoDS_Shape s = bo_unwrap(mk.Shape());
  if (s.IsNull() || s.ShapeType() != TopAbs_WIRE) throw std::runtime_error("RuntimeError");
  return TopoDS::Wire(s);
}

// A straight prism with every side leaned about its own base edge, so two
// sides that meet in a corner still meet in an edge. `angle` in radians, null
// when the kernel will not lean them, as where the outline would lose an edge
// before the far end.
inline TopoDS_Shape bo_prism_draft(const TopoDS_Face &face, const gp_Vec &v, double angle) {
  try {
    BRepPrimAPI_MakePrism mk(face, v);
    TopoDS_Shape prism = mk.Shape();
    if (prism.ShapeType() != TopAbs_SOLID) return TopoDS_Shape();
    const TopoDS_Shape first = mk.FirstShape(), last = mk.LastShape();
    TopExp_Explorer vx(face, TopAbs_VERTEX);
    if (!vx.More()) return TopoDS_Shape();
    const gp_Dir dir(v);
    const gp_Pln neutral(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())), dir);
    BRepOffsetAPI_DraftAngle draft(prism);
    for (TopExp_Explorer ex(prism, TopAbs_FACE); ex.More(); ex.Next()) {
      if (ex.Current().IsSame(first) || ex.Current().IsSame(last)) continue;
      draft.Add(TopoDS::Face(ex.Current()), dir, angle, neutral);
      if (!draft.AddDone()) return TopoDS_Shape();
    }
    draft.Build();
    if (!draft.IsDone()) return TopoDS_Shape();
    TopoDS_Shape s = draft.Shape();
    if (s.IsNull() || s.ShapeType() != TopAbs_SOLID || !BRepCheck_Analyzer(s).IsValid()) return TopoDS_Shape();
    double straight = bo_volume(prism), leaned = bo_volume(s);
    bool fits = angle > 0 ? leaned > 0 && leaned < straight : leaned > straight;
    return fits ? s : TopoDS_Shape();
  } catch (...) {
    return TopoDS_Shape();
  }
}

// A convex outline cut down to the side of a line where a x + b y + c >= 0.
inline std::vector<gp_XY> bo_clip_half(const std::vector<gp_XY> &poly, double a, double b, double c) {
  std::vector<gp_XY> out;
  const size_t n = poly.size();
  for (size_t i = 0; i < n; ++i) {
    const gp_XY &p = poly[i], &q = poly[(i + 1) % n];
    const double dp = a * p.X() + b * p.Y() + c, dq = a * q.X() + b * q.Y() + c;
    if (dp >= 0) out.push_back(p);
    if ((dp >= 0) != (dq >= 0)) out.push_back(p + (q - p) * (dp / (dp - dq)));
  }
  return out;
}

// The convex solid over `outline` between the plane z = low(p) and the level
// z = top, in the frame (o, x, y, w). Null when it has no thickness.
template <typename Low>
inline TopoDS_Shape bo_trough(const gp_Pnt &o, const gp_Vec &x, const gp_Vec &y, const gp_Vec &w,
                              const std::vector<gp_XY> &outline, Low low, double top) {
  std::vector<gp_XY> poly;
  for (const gp_XY &p : outline)
    if (poly.empty() || (p - poly.back()).Modulus() > 1e-7) poly.push_back(p);
  while (poly.size() > 1 && (poly.front() - poly.back()).Modulus() <= 1e-7) poly.pop_back();
  const size_t n = poly.size();
  if (n < 3) return TopoDS_Shape();
  std::vector<gp_Pnt> lo, hi;
  bool thick = false;
  for (const gp_XY &p : poly) {
    const gp_Pnt foot = o.Translated(x * p.X() + y * p.Y());
    const double z = low(p);
    hi.push_back(foot.Translated(w * top));
    if (top - z < 1e-9) {
      lo.push_back(hi.back());
    } else {
      lo.push_back(foot.Translated(w * z));
      thick = true;
    }
  }
  if (!thick) return TopoDS_Shape();
  BRepBuilderAPI_Sewing sew(1e-7);
  auto face = [&](const std::vector<gp_Pnt> &ring) {
    std::vector<gp_Pnt> pts;
    for (const gp_Pnt &p : ring)
      if (pts.empty() || p.Distance(pts.back()) > 1e-9) pts.push_back(p);
    while (pts.size() > 1 && pts.front().Distance(pts.back()) <= 1e-9) pts.pop_back();
    if (pts.size() < 3) return;
    gp_XYZ normal(0, 0, 0);
    BRepBuilderAPI_MakePolygon ring3;
    for (size_t i = 0; i < pts.size(); ++i) {
      normal += (pts[i].XYZ() - pts[0].XYZ()).Crossed(pts[(i + 1) % pts.size()].XYZ() - pts[0].XYZ());
      ring3.Add(pts[i]);
    }
    ring3.Close();
    if (normal.Modulus() < 1e-14) return;
    sew.Add(BRepBuilderAPI_MakeFace(gp_Pln(pts[0], gp_Dir(normal)), ring3.Wire(), true).Face());
  };
  face(hi);
  face(lo);
  for (size_t i = 0; i < n; ++i) {
    const size_t j = (i + 1) % n;
    face({lo[i], lo[j], hi[j], hi[i]});
  }
  sew.Perform();
  const TopoDS_Shape shell = sew.SewedShape();
  if (shell.IsNull() || shell.ShapeType() != TopAbs_SHELL) return TopoDS_Shape();
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell)).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// The tapered prism of a straight sided outline as the straight prism less,
// for every side, what lies outside that side's leaned plane. A side's say
// ends at the line that is as far from it as from its neighbour. So the sides
// still meet in an edge at every corner, and unlike bo_prism_draft and the
// loft it does not need every side to reach the far end: a side that closes
// up before it ends in a ridge, and an outline that pinches off comes out as
// the pieces it leaves. Narrowing tapers only. The cutting solids start `gap`
// outside the prism and overlap by `gap` at an outside corner, where either
// may take what the other takes, the kernel's boolean is surer of crossings
// than of faces that coincide. Null when a side is not a line or a corner
// turns back on itself.
inline TopoDS_Shape bo_prism_wedged(const TopoDS_Face &face, const gp_Vec &v, double angle) {
  try {
    const double h = v.Magnitude(), k = std::tan(angle);
    if (!(angle > 0) || !(h > 0)) return TopoDS_Shape();
    TopExp_Explorer vx(face, TopAbs_VERTEX);
    if (!vx.More()) return TopoDS_Shape();
    const gp_Ax2 frame(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())), gp_Dir(v));
    const gp_Pnt o = frame.Location();
    const gp_Vec x(frame.XDirection()), y(frame.YDirection()), w(frame.Direction());
    const TopoDS_Wire outer = BRepTools::OuterWire(face);
    std::vector<std::vector<gp_XY>> loops;
    double shortest = std::numeric_limits<double>::max(), reach = h;
    for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
      const TopoDS_Wire wire = TopoDS::Wire(wx.Current());
      std::vector<gp_XY> loop;
      for (BRepTools_WireExplorer ex(wire, face); ex.More(); ex.Next()) {
        if (BRepAdaptor_Curve(ex.Current()).GetType() != GeomAbs_Line) return TopoDS_Shape();
        const gp_Vec d(o, BRep_Tool::Pnt(ex.CurrentVertex()));
        if (std::abs(d.Dot(w)) > 1e-6) return TopoDS_Shape();
        loop.emplace_back(d.Dot(x), d.Dot(y));
      }
      TopTools_IndexedMapOfShape edges;
      TopExp::MapShapes(wire, TopAbs_EDGE, edges);
      const size_t n = loop.size();
      if (n < 3 || n != (size_t)edges.Extent()) return TopoDS_Shape();
      double area = 0;
      for (size_t i = 0; i < n; ++i) {
        const gp_XY &p = loop[i], &q = loop[(i + 1) % n];
        area += p.Crossed(q);
        shortest = std::min(shortest, (q - p).Modulus());
        reach = std::max(reach, (p - loop[0]).Modulus());
      }
      // Material lies to the left of every side: the outer loop runs
      // anticlockwise seen along -w, a hole clockwise.
      if ((area > 0) != wire.IsSame(outer)) std::reverse(loop.begin(), loop.end());
      loops.push_back(loop);
    }
    const double gap = std::min(1e-3 * reach, 0.05 * shortest);
    if (gap < 1e-6) return TopoDS_Shape();
    const double top = h + 1e-3 * reach, depth = top * k, past = 12 * (depth + gap);
    TopTools_ListOfShape tools;
    for (const std::vector<gp_XY> &loop : loops) {
      const size_t n = loop.size();
      std::vector<gp_XY> u(n), in(n);
      std::vector<double> len(n);
      for (size_t i = 0; i < n; ++i) {
        const gp_XY d = loop[(i + 1) % n] - loop[i];
        len[i] = d.Modulus();
        u[i] = d / len[i];
        in[i] = gp_XY(-u[i].Y(), u[i].X());
      }
      for (size_t i = 0; i < n; ++i) {
        const gp_XY a = loop[i];
        auto at = [&](double t, double s) { return a + u[i] * t + in[i] * s; };
        std::vector<gp_XY> zone = {at(-past, -gap), at(len[i] + past, -gap), at(len[i] + past, depth), at(-past, depth)};
        for (int end = 0; end < 2; ++end) {
          const size_t other = end == 0 ? (i + n - 1) % n : (i + 1) % n;
          const gp_XY corner = end == 0 ? a : loop[(i + 1) % n];
          const double turn = end == 0 ? u[other].Crossed(u[i]) : u[i].Crossed(u[other]);
          const double same = u[other].Dot(u[i]);
          // An inside corner this sharp has a mitre many times the taper long.
          if (same < -0.98 && turn <= 1e-9) return TopoDS_Shape();
          const bool outside = turn >= 0;
          gp_XY across = (in[other] - in[i]) * (outside ? 1.0 : -1.0);
          if (across.Modulus() < 1e-9) across = u[i] * (end == 0 ? 1.0 : -1.0);
          across /= across.Modulus();
          zone = bo_clip_half(zone, across.X(), across.Y(), -across.Dot(corner) + (outside ? gap : 0.0));
        }
        const gp_XY inward = in[i];
        const TopoDS_Shape wedge =
            bo_trough(o, x, y, w, zone, [&](const gp_XY &p) { return inward.Dot(p - a) / k; }, top);
        if (!wedge.IsNull()) tools.Append(wedge);
      }
    }
    if (tools.IsEmpty()) return TopoDS_Shape();
    const TopoDS_Shape prism = BRepPrimAPI_MakePrism(face, v).Shape();
    const TopoDS_Shape out = bo_unify(bo_bool_run(prism, tools, 1, true, 0.0));
    // A side the boolean left standing shows as a face that is neither level
    // nor leaned by the taper.
    const double lean = std::sin(angle);
    for (TopExp_Explorer ex(out, TopAbs_FACE); ex.More(); ex.Next()) {
      BRepAdaptor_Surface surf(TopoDS::Face(ex.Current()));
      if (surf.GetType() != GeomAbs_Plane) return TopoDS_Shape();
      const double up = std::abs(surf.Plane().Axis().Direction().Dot(gp_Dir(v)));
      if (std::abs(up - 1) > 1e-6 && std::abs(up - lean) > 1e-6) return TopoDS_Shape();
    }
    return out;
  } catch (...) {
    return TopoDS_Shape();
  }
}

// Whether `s` can be the tapered prism along `v` of a face through `o` whose
// straight prism holds `straight` mm3: a sound solid that is smaller when it
// narrows and larger when it flares, and whose sections nest. Where an outline
// closes up before the far end the kernel runs a side on through its
// neighbour or through its own apex, a cone becomes an hourglass, and that is
// a sound solid of a plausible volume. What tells it apart is that a point of
// it does not have the solid under it all the way to the wide end.
inline bool bo_taper_fits(const TopoDS_Shape &s, const gp_Pnt &o, const gp_Vec &v, double straight, double angle) {
  try {
    if (s.IsNull()) return false;
    TopTools_IndexedMapOfShape solids;
    TopExp::MapShapes(s, TopAbs_SOLID, solids);
    if (solids.Extent() == 0) return false;
    // DPrism hands a closed spline outline back as a compound of the solid and
    // two loose faces the kernel calls unorientable. The solid is what becomes
    // the body, so it alone is judged.
    const TopoDS_Shape body = solids.Extent() == 1 ? solids(1) : s;
    if (!BRepCheck_Analyzer(body).IsValid()) return false;
    const double signedVol = bo_volume(body), vol = std::abs(signedVol);
    if (!(angle > 0 ? vol > 0 && vol < straight : vol > straight)) return false;
    const double len = v.Magnitude();
    const gp_Vec w = v / len;
    TopTools_IndexedMapOfShape verts;
    TopExp::MapShapes(body, TopAbs_VERTEX, verts);
    std::vector<gp_Pnt> under;
    for (int i = 1; i <= verts.Extent(); ++i) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(verts(i)));
      const double h = gp_Vec(o, p).Dot(w);
      const double back = angle > 0 ? h : h - len;
      if (std::abs(back) > 1e-6 * len) under.push_back(p.Translated(w * (-back / 2)));
    }
    // An inside out solid is righted later by bo_unify_body, here its outside
    // is its material.
    const TopAbs_State hollow = signedVol < 0 ? TopAbs_IN : TopAbs_OUT;
    BRepClass3d_SolidClassifier where(body);
    const size_t step = std::max<size_t>(1, under.size() / 64);
    for (size_t i = 0; i < under.size(); i += step) {
      where.Perform(under[i], 1e-7);
      if (where.State() == hollow) return false;
    }
    return true;
  } catch (...) {
    return false;
  }
}

// `s` with its tolerances put right when they are all the kernel has against
// its one solid, else `s` as it is. DPrism leaves the apex where an arm of the
// outline closes up, and a vertex of some spline outlines, off its curve by
// more than the vertex allows. The solid is the right one all the same.
inline TopoDS_Shape bo_taper_mended(const TopoDS_Shape &s) {
  try {
    if (s.IsNull()) return s;
    TopTools_IndexedMapOfShape solids;
    TopExp::MapShapes(s, TopAbs_SOLID, solids);
    if (solids.Extent() != 1 || BRepCheck_Analyzer(solids(1)).IsValid()) return s;
    ShapeFix_Shape fix(solids(1));
    fix.Perform();
    const TopoDS_Shape mended = fix.Shape();
    TopTools_IndexedMapOfShape had, has;
    TopExp::MapShapes(solids(1), TopAbs_FACE, had);
    TopExp::MapShapes(mended, TopAbs_FACE, has);
    const double before = bo_volume(solids(1)), after = bo_volume(mended);
    if (has.Extent() == had.Extent() && std::abs(after - before) <= 1e-6 * std::abs(before) &&
        BRepCheck_Analyzer(mended).IsValid())
      return mended;
  } catch (...) {
  }
  return s;
}

// Whether DPrism closed an inside corner of the outline with a sliver of a
// cone, whose apex is then the corner itself, in the plane of the face through
// `o`. The cone over an arc of the outline has its apex off that plane.
inline bool bo_taper_rounded(const TopoDS_Shape &s, const gp_Pnt &o, const gp_Vec &v) {
  const double len = v.Magnitude();
  for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) {
    BRepAdaptor_Surface surf(TopoDS::Face(ex.Current()));
    if (surf.GetType() == GeomAbs_Cone && std::abs(gp_Vec(o, surf.Cone().Apex()).Dot(v)) < 1e-6 * len * (1 + len))
      return true;
  }
  return false;
}

// `s` on the side of the plane through `o` that `v` points to. For an outline
// drawn clockwise with an arc or a spline in it DPrism builds behind the
// plane, where its mirror image is the prism asked for.
inline TopoDS_Shape bo_taper_sided(const TopoDS_Shape &s, const gp_Pnt &o, const gp_Vec &v) {
  if (s.IsNull()) return s;
  const double len = v.Magnitude();
  double low = 0, high = 0;
  for (TopExp_Explorer ex(s, TopAbs_VERTEX); ex.More(); ex.Next()) {
    const double h = gp_Vec(o, BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()))).Dot(v) / len;
    low = std::min(low, h);
    high = std::max(high, h);
  }
  if (!(low < -1e-6 * len && high < 1e-6 * len)) return s;
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(o, gp_Dir(v)));
  return BRepBuilderAPI_Transform(s, mirror, true).Shape();
}

// What a side of a tapered prism carries on as past a corner: its plane, or
// the cone over an arc of the outline.
struct BoTaperSide {
  bool round = false;
  gp_Pln plane;
  gp_Cone cone;
};

// Where a side crosses the level z = top: a line through `at` along `dir`, or
// a circle of radius `r` about `at`.
struct BoTaperTrace {
  bool round = false;
  gp_XY at, dir;
  double r = 0;
};

inline BoTaperTrace bo_taper_trace(const BoTaperSide &s, double top) {
  BoTaperTrace t;
  t.round = s.round;
  if (s.round) {
    const gp_Pnt apex = s.cone.Apex();
    t.at = gp_XY(apex.X(), apex.Y());
    t.r = std::abs((top - apex.Z()) * std::tan(s.cone.SemiAngle()));
  } else {
    const gp_Dir n = s.plane.Axis().Direction();
    const gp_Pnt o = s.plane.Location();
    const double flat = n.X() * n.X() + n.Y() * n.Y();
    const double c = n.X() * o.X() + n.Y() * o.Y() + n.Z() * (o.Z() - top);
    t.at = gp_XY(n.X() * c / flat, n.Y() * c / flat);
    t.dir = gp_XY(-n.Y(), n.X()) / std::sqrt(flat);
  }
  return t;
}

// The crossing of two traces that lies nearest `by`, false when they miss.
inline bool bo_taper_meet(const BoTaperTrace &a, const BoTaperTrace &b, const gp_XY &by, gp_XY &out) {
  std::vector<gp_XY> hits;
  if (!a.round && !b.round) {
    const double den = a.dir.Crossed(b.dir);
    if (std::abs(den) < 1e-9) return false;
    hits.push_back(a.at + a.dir * ((b.at - a.at).Crossed(b.dir) / den));
  } else if (a.round != b.round) {
    const BoTaperTrace &line = a.round ? b : a, &ring = a.round ? a : b;
    const gp_XY foot = line.at + line.dir * (ring.at - line.at).Dot(line.dir);
    const double h2 = ring.r * ring.r - (foot - ring.at).SquareModulus();
    if (h2 < -1e-12) return false;
    const double h = std::sqrt(std::max(h2, 0.0));
    hits.push_back(foot + line.dir * h);
    hits.push_back(foot - line.dir * h);
  } else {
    const gp_XY d = b.at - a.at;
    const double l = d.Modulus();
    if (l < 1e-12) return false;
    const double x = (l * l + a.r * a.r - b.r * b.r) / (2 * l), h2 = a.r * a.r - x * x;
    if (h2 < -1e-12) return false;
    const gp_XY u = d / l, n(-u.Y(), u.X());
    const double h = std::sqrt(std::max(h2, 0.0));
    hits.push_back(a.at + u * x + n * h);
    hits.push_back(a.at + u * x - n * h);
  }
  out = hits[0];
  for (const gp_XY &p : hits)
    if ((p - by).Modulus() < (out - by).Modulus()) out = p;
  return true;
}

// The edge two sides meet in, from the outline's corner to where their traces
// cross at the far end: a line for two planes, else a conic. Two cones of one
// lean about parallel axes meet in a plane too, their equations differ by a
// term without a square.
inline TopoDS_Edge bo_taper_ridge(const BoTaperSide &a, const BoTaperSide &b, const TopoDS_Vertex &from,
                                  const TopoDS_Vertex &to) {
  if (!a.round && !b.round) return BRepBuilderAPI_MakeEdge(from, to).Edge();
  gp_Pln plane = a.round ? b.plane : a.plane;
  if (a.round && b.round) {
    const gp_Pnt p = a.cone.Apex(), q = b.cone.Apex();
    const double k2 = std::pow(std::tan(a.cone.SemiAngle()), 2);
    const double A = -2 * (p.X() - q.X()), B = -2 * (p.Y() - q.Y()), C = 2 * k2 * (p.Z() - q.Z());
    const double D = p.X() * p.X() + p.Y() * p.Y() - q.X() * q.X() - q.Y() * q.Y() - k2 * (p.Z() * p.Z() - q.Z() * q.Z());
    const double n = std::sqrt(A * A + B * B + C * C);
    if (n < 1e-12) throw std::runtime_error("Taper_NotDone");
    plane = gp_Pln(A / n, B / n, C / n, D / n);
  }
  GeomAPI_IntSS meet(new Geom_Plane(plane), new Geom_ConicalSurface(a.round ? a.cone : b.cone), 1e-9);
  if (!meet.IsDone()) throw std::runtime_error("Taper_NotDone");
  const gp_Pnt pf = BRep_Tool::Pnt(from), pt = BRep_Tool::Pnt(to);
  for (int i = 1; i <= meet.NbLines(); ++i) {
    const Handle(Geom_Curve) &c = meet.Line(i);
    GeomAPI_ProjectPointOnCurve onFrom(pf, c), onTo(pt, c);
    if (onFrom.NbPoints() == 0 || onTo.NbPoints() == 0) continue;
    if (onFrom.LowerDistance() + onTo.LowerDistance() > 1e-6) continue;
    const double u = onFrom.LowerDistanceParameter(), v = onTo.LowerDistanceParameter();
    if (!c->IsPeriodic())
      return u < v ? BRepBuilderAPI_MakeEdge(c, from, to, u, v).Edge() : BRepBuilderAPI_MakeEdge(c, to, from, v, u).Edge();
    const double turn = c->Period();
    const double d = v - u + (v < u ? turn : 0);
    return d <= turn / 2 ? BRepBuilderAPI_MakeEdge(c, from, to, u, u + d).Edge()
                         : BRepBuilderAPI_MakeEdge(c, to, from, v, v + turn - d).Edge();
  }
  throw std::runtime_error("Taper_NotDone");
}

// A side's trace at the level z = top between two vertices of it, the short
// way round a cone.
inline TopoDS_Edge bo_taper_level(const BoTaperSide &s, double top, const TopoDS_Vertex &from, const TopoDS_Vertex &to) {
  if (!s.round) return BRepBuilderAPI_MakeEdge(from, to).Edge();
  const gp_Pnt apex = s.cone.Apex();
  const gp_Circ circ(gp_Ax2(gp_Pnt(apex.X(), apex.Y(), top), gp::DZ()),
                     std::abs((top - apex.Z()) * std::tan(s.cone.SemiAngle())));
  const double u = ElCLib::Parameter(circ, BRep_Tool::Pnt(from)), v = ElCLib::Parameter(circ, BRep_Tool::Pnt(to));
  const double d = v - u + (v < u ? 2 * M_PI : 0);
  Handle(Geom_Curve) c = new Geom_Circle(circ);
  return d <= M_PI ? BRepBuilderAPI_MakeEdge(c, from, to, u, u + d).Edge()
                   : BRepBuilderAPI_MakeEdge(c, to, from, v, v + 2 * M_PI - d).Edge();
}

// The piece of a side's surface inside a ring of edges.
inline TopoDS_Face bo_taper_face(const BoTaperSide &s, const TopTools_ListOfShape &ring) {
  BRepBuilderAPI_MakeWire mw;
  mw.Add(ring);
  if (!mw.IsDone()) throw std::runtime_error("Taper_NotDone");
  Handle(Geom_Surface) surf;
  if (s.round) surf = new Geom_ConicalSurface(s.cone);
  else surf = new Geom_Plane(s.plane);
  TopoDS_Wire w = mw.Wire();
  for (int turn = 0; turn < 2; ++turn) {
    BRepBuilderAPI_MakeFace mf(surf, w, turn == 0);
    if (!mf.IsDone()) break;
    ShapeFix_Face fix(mf.Face());
    fix.Perform();
    const TopoDS_Face f = fix.Face();
    GProp_GProps g;
    BRepGProp::SurfaceProperties(f, g);
    if (g.Mass() > 0) return f;
    // On a cone the kernel takes the ring the wrong way round at times and
    // makes the face of everything outside it.
    w = TopoDS::Wire(BRepTools::OuterWire(f).Reversed());
  }
  throw std::runtime_error("Taper_NotDone");
}

// `s`, a tapered prism standing on z = 0 and ending at z = top, with each
// corner DPrism rounded brought to an edge. DPrism rounds with a sliver of a
// cone between two generators from the outline's corner and an arc at the far
// end. The sliver is replaced by its two neighbours carried on until they
// meet: a plane or the cone over an arc as it is, a spline's side as the plane
// that touches it along the generator. Null when a sliver does not reach the
// far end whole, as where a side beside it closed up, when the sides would
// meet more than 30 times the taper away, or when the edge they meet in runs
// through another side, which shows as an unsound face at the far end.
inline TopoDS_Shape bo_taper_sharpened(const TopoDS_Shape &s, double top) {
  TopTools_IndexedMapOfShape solids;
  TopExp::MapShapes(s, TopAbs_SOLID, solids);
  if (solids.Extent() != 1) return TopoDS_Shape();
  const TopoDS_Shape body = solids(1);
  const double eps = 1e-6 * (1 + top);
  auto leans = [](const TopoDS_Face &f, gp_Cone &cone) {
    BRepAdaptor_Surface surf(f);
    if (surf.GetType() != GeomAbs_Cone) return false;
    cone = surf.Cone();
    return std::abs(std::abs(cone.Axis().Direction().Z()) - 1) < 1e-9;
  };
  TopTools_IndexedDataMapOfShapeListOfShape owners;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, owners);
  std::vector<TopoDS_Face> kept, made;
  NCollection_DataMap<TopoDS_Shape, TopTools_ListOfShape, TopTools_ShapeMapHasher> swap;
  for (TopExp_Explorer fx(body, TopAbs_FACE); fx.More(); fx.Next()) {
    const TopoDS_Face sliver = TopoDS::Face(fx.Current());
    gp_Cone cone;
    if (!leans(sliver, cone) || std::abs(cone.Apex().Z()) > eps) {
      kept.push_back(sliver);
      continue;
    }
    const gp_Pnt apex = cone.Apex();
    TopoDS_Edge gen[2], arc;
    int gens = 0;
    for (TopExp_Explorer ex(sliver, TopAbs_EDGE); ex.More(); ex.Next()) {
      const TopoDS_Edge e = TopoDS::Edge(ex.Current());
      if (BRep_Tool::Degenerated(e)) continue;
      BRepAdaptor_Curve c(e);
      const double z0 = c.Value(c.FirstParameter()).Z(), z1 = c.Value(c.LastParameter()).Z();
      const bool low0 = std::abs(z0) < eps, low1 = std::abs(z1) < eps;
      const bool high0 = std::abs(z0 - top) < eps, high1 = std::abs(z1 - top) < eps;
      if (high0 && high1 && arc.IsNull()) arc = e;
      else if (((low0 && high1) || (high0 && low1)) && gens < 2) gen[gens++] = e;
      else return TopoDS_Shape();
    }
    if (gens != 2 || arc.IsNull()) return TopoDS_Shape();
    BoTaperSide side[2];
    TopoDS_Vertex high[2], foot;
    for (int i = 0; i < 2; ++i) {
      TopoDS_Face beside;
      int n = 0;
      for (TopTools_ListOfShape::Iterator it(owners.FindFromKey(gen[i])); it.More(); it.Next())
        if (!it.Value().IsSame(sliver)) {
          beside = TopoDS::Face(it.Value());
          ++n;
        }
      if (n != 1) return TopoDS_Shape();
      TopoDS_Vertex a, b;
      TopExp::Vertices(gen[i], a, b);
      const bool rises = BRep_Tool::Pnt(b).Z() > BRep_Tool::Pnt(a).Z();
      high[i] = rises ? b : a;
      if (i == 0) foot = rises ? a : b;
      BRepAdaptor_Surface surf(beside);
      gp_Cone over;
      if (surf.GetType() == GeomAbs_Plane) {
        side[i].plane = surf.Plane();
      } else if (leans(beside, over)) {
        if (std::abs(over.Apex().Z()) <= eps) return TopoDS_Shape();
        side[i].round = true;
        side[i].cone = over;
      } else {
        const gp_Vec up(apex, BRep_Tool::Pnt(high[i]));
        side[i].plane = gp_Pln(apex, gp_Dir(gp_Vec(-up.Y(), up.X(), 0).Crossed(up)));
      }
    }
    BRepAdaptor_Curve round(arc);
    const gp_Pnt mid = round.Value((round.FirstParameter() + round.LastParameter()) / 2);
    const gp_XY corner(apex.X(), apex.Y());
    gp_XY tip;
    // The sides meet beyond the middle of the arc, seen from the corner.
    if (!bo_taper_meet(bo_taper_trace(side[0], top), bo_taper_trace(side[1], top),
                       corner + (gp_XY(mid.X(), mid.Y()) - corner) * 1.5, tip))
      return TopoDS_Shape();
    if ((tip - corner).Modulus() > 30 * top * std::abs(std::tan(cone.SemiAngle()))) return TopoDS_Shape();
    const TopoDS_Vertex peak = BRepBuilderAPI_MakeVertex(gp_Pnt(tip.X(), tip.Y(), top)).Vertex();
    const TopoDS_Edge ridge = bo_taper_ridge(side[0], side[1], foot, peak);
    TopTools_ListOfShape level;
    for (int i = 0; i < 2; ++i) {
      const TopoDS_Edge e = bo_taper_level(side[i], top, high[i], peak);
      level.Append(e);
      TopTools_ListOfShape ring;
      ring.Append(gen[i]);
      ring.Append(e);
      ring.Append(ridge);
      made.push_back(bo_taper_face(side[i], ring));
    }
    swap.Bind(arc, level);
  }
  if (made.empty()) return body;
  // DPrism leaves the ends of a spline's side off their curves by up to a
  // tenth of a micron, and the new faces have to sew to them.
  double loose = 1e-6;
  for (TopExp_Explorer vx(body, TopAbs_VERTEX); vx.More(); vx.Next())
    loose = std::max(loose, 2 * BRep_Tool::Tolerance(TopoDS::Vertex(vx.Current())));
  BRepBuilderAPI_Sewing sew(std::min(loose, 1e-3));
  for (const TopoDS_Face &f : kept) {
    bool hit = false;
    TopTools_ListOfShape ring;
    for (TopExp_Explorer ex(f, TopAbs_EDGE); ex.More(); ex.Next()) {
      if (!swap.IsBound(ex.Current())) {
        ring.Append(ex.Current());
        continue;
      }
      hit = true;
      for (TopTools_ListOfShape::Iterator it(swap.Find(ex.Current())); it.More(); it.Next()) ring.Append(it.Value());
    }
    if (!hit) {
      sew.Add(f);
      continue;
    }
    BRepAdaptor_Surface surf(f);
    TopTools_IndexedMapOfShape loops;
    TopExp::MapShapes(f, TopAbs_WIRE, loops);
    if (surf.GetType() != GeomAbs_Plane || loops.Extent() != 1) return TopoDS_Shape();
    BoTaperSide lid;
    lid.plane = surf.Plane();
    const TopoDS_Face level = bo_taper_face(lid, ring);
    if (!BRepCheck_Analyzer(level).IsValid()) return TopoDS_Shape();
    sew.Add(level);
  }
  for (const TopoDS_Face &f : made) sew.Add(f);
  sew.Perform();
  const TopoDS_Shape shell = sew.SewedShape();
  if (shell.IsNull() || shell.ShapeType() != TopAbs_SHELL) return TopoDS_Shape();
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell)).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// The tapered prism as DPrism builds each loop of the face alone, a hole
// leaning the other way and taken out of the outer loop's, with every corner
// it rounded brought to an edge by bo_taper_sharpened. DPrism is only to be
// had upwards off a face that looks up, so the face is turned to lie in XY
// with `v` up, tapered there and turned back. `built` is the prism DPrism has
// made of the face where it lies, to start from in place of a new one.
// `rounded` is set when a loop was built and a corner of it could not be
// brought to an edge.
inline TopoDS_Shape bo_prism_sharp(const TopoDS_Face &face, const gp_Pnt &o, const gp_Vec &v, double angle,
                                   const TopoDS_Shape &built, bool &rounded) {
  try {
    const double len = v.Magnitude();
    const gp_Vec rise(0, 0, len);
    gp_Trsf up;
    up.SetDisplacement(gp_Ax3(o, gp_Dir(v)), gp_Ax3(gp::XOY()));
    const TopoDS_Face flat = TopoDS::Face(BRepBuilderAPI_Transform(face, up, true).Shape());
    const TopoDS_Wire outer = BRepTools::OuterWire(flat);
    TopTools_IndexedMapOfShape loops;
    TopExp::MapShapes(flat, TopAbs_WIRE, loops);
    TopoDS_Shape whole;
    BoShape holes = bo_compound_new();
    bool holed = false;
    for (int i = 1; i <= loops.Extent(); ++i) {
      const bool hole = !loops(i).IsSame(outer);
      const double a = hole ? -angle : angle;
      TopoDS_Shape leaned;
      if (loops.Extent() == 1 && !built.IsNull()) {
        leaned = BRepBuilderAPI_Transform(built, up, true).Shape();
      } else {
        const TopoDS_Face loop = loops.Extent() == 1 ? flat : BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), TopoDS::Wire(loops(i)), true).Face();
        LocOpe_DPrism dp(loop, len / std::cos(a), a);
        leaned = bo_taper_mended(bo_taper_sided(dp.Shape(), gp::Origin(), rise));
      }
      const TopoDS_Shape s = bo_taper_mended(bo_taper_sharpened(leaned, len));
      if (s.IsNull()) {
        TopTools_IndexedMapOfShape solids;
        if (!leaned.IsNull()) TopExp::MapShapes(leaned, TopAbs_SOLID, solids);
        rounded = solids.Extent() == 1 && BRepCheck_Analyzer(solids(1)).IsValid() && bo_taper_rounded(leaned, gp::Origin(), rise);
        return TopoDS_Shape();
      }
      if (hole) {
        bo_compound_add(*holes, s);
        holed = true;
      } else {
        whole = s;
      }
    }
    if (whole.IsNull()) return TopoDS_Shape();
    if (holed) whole = *bo_boolean(whole, *holes, 1, true, 0.0, true);
    // Turned back, a solid with an arc that closed up can fail the kernel's
    // check by a vertex tolerance it passed lying flat.
    return bo_taper_mended(BRepBuilderAPI_Transform(whole, up.Inverted(), true).Shape());
  } catch (...) {
    return TopoDS_Shape();
  }
}

// What ends in a corner of the outline: 0 nothing but lines, 1 an arc, 2 a
// spline. The loft joins the ends of such a side to the ends of its offset
// with straight edges, so its face is not the cone or the leaned surface of
// that side, and the corner is not where that surface meets its neighbour's:
// a rectangle with a half round bump of 4 mm flared 30 degrees over 1.5 mm
// came out 0.076 mm3 short. With a spline the loft is not taken at all:
// the same bump as a spline came out 0.2 mm3 short and as a solid no STEP
// file could be written of, and one of eleven poles as 406.9 mm3 drawn one
// way round and 415.3 the other.
inline int bo_outline_corner_curve(const TopoDS_Face &face) {
  int most = 0;
  for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
    std::vector<gp_Vec> in, out;
    std::vector<int> kind;
    for (BRepTools_WireExplorer ex(TopoDS::Wire(wx.Current()), face); ex.More(); ex.Next()) {
      BRepAdaptor_Curve c(ex.Current());
      gp_Pnt p;
      gp_Vec a, b;
      c.D1(c.FirstParameter(), p, a);
      c.D1(c.LastParameter(), p, b);
      if (a.Magnitude() < 1e-12 || b.Magnitude() < 1e-12) return 2;
      a.Normalize();
      b.Normalize();
      const bool back = ex.Current().Orientation() == TopAbs_REVERSED;
      in.push_back(back ? -b : a);
      out.push_back(back ? -a : b);
      kind.push_back(c.GetType() == GeomAbs_Line ? 0 : c.GetType() == GeomAbs_Circle ? 1 : 2);
    }
    const size_t n = in.size();
    for (size_t i = 0; n > 1 && i < n; ++i) {
      const size_t j = (i + 1) % n;
      if (out[i].Crossed(in[j]).Magnitude() > 1e-4 || out[i].Dot(in[j]) < 0) most = std::max({most, kind[i], kind[j]});
    }
  }
  return most;
}

// Solid.extrude_taper: LocOpe_DPrism when it applies, else a loft between each
// wire and its 2D offset at the far end, holes subtracted. Either is taken
// only when bo_taper_fits, and the loft first only of an outline it is exact
// for, see bo_outline_corner_curve. Where DPrism rounded a corner, and where
// neither fits, bo_prism_draft, then bo_prism_wedged and then bo_prism_sharp
// stand in. Of those only the second can build an outline that closes up
// before the far end, and only for straight sides. A solid with a rounded
// corner is never handed out: with a spline in the outline too, a cut over a
// freeform face came back refused, or with the whole tool's volume gone from
// a body the tool only dipped into.
inline BoShape bo_prism_taper(const TopoDS_Shape &faceShape, double dx, double dy, double dz,
                              double taper, double ox, double oy, double oz, double xx, double xy,
                              double xz, double nx, double ny, double nz, bool dprism) {
  BO_GUARD(
      TopoDS_Face face = TopoDS::Face(faceShape);
      double len = std::sqrt(dx * dx + dy * dy + dz * dz);
      TopoDS_Wire outer = BRepTools::OuterWire(face);
      const double rad = taper * M_PI / 180.0;
      const gp_Vec along(dx, dy, dz);
      const double straight = std::abs(bo_volume(BRepPrimAPI_MakePrism(face, along).Shape()));
      const gp_Pnt base = BRep_Tool::Pnt(TopExp::FirstVertex(TopoDS::Edge(TopExp_Explorer(outer, TopAbs_EDGE).Current())));
      auto fits = [&](const TopoDS_Shape &s) { return bo_taper_fits(s, base, along, straight, rad); };
      TopoDS_Shape first;
      bool preferred = true;
      try {
        if (dprism) {
          LocOpe_DPrism dp(face, len / std::cos(rad), rad);
          first = bo_taper_sided(dp.Shape(), base, along);
          // DPrism closes each inside corner of the outline with a sliver of a
          // cone whose apex is the outline's own vertex. Where that apex lies
          // on a freeform face of a body, the kernel finds no intersection
          // curve for the sliver, and a cut hands back the body with the whole
          // tool beside it. Leaned sides meet in an edge there, which is also
          // what the loft gives in every other direction.
          // Where an arm closed up DPrism has fewer faces than the outline has
          // sides, so the slivers are looked for as well as counted.
          TopTools_IndexedMapOfShape sides;
          TopTools_IndexedMapOfShape rim;
          TopExp::MapShapes(first, TopAbs_FACE, sides);
          TopExp::MapShapes(outer, TopAbs_EDGE, rim);
          preferred = sides.Extent() <= rim.Extent() + 2 && !bo_taper_rounded(first, base, along);
        } else {
          gp_Trsf toWorld = bo_plane_trsf(ox, oy, oz, xx, xy, xz, nx, ny, nz);
          gp_Trsf toLocal = toWorld.Inverted();
          double amt = -len * std::tan(rad);
          gp_Trsf lift;
          lift.SetTranslation(along);
          std::vector<TopoDS_Wire> wires{outer};
          for (TopExp_Explorer ex(face, TopAbs_WIRE); ex.More(); ex.Next())
            if (!ex.Current().IsSame(outer)) wires.push_back(TopoDS::Wire(ex.Current()));
          std::vector<TopoDS_Shape> solids;
          for (size_t i = 0; i < wires.size(); ++i) {
            double flip = i > 0 ? -1.0 : 1.0;
            TopoDS_Wire local = TopoDS::Wire(BRepBuilderAPI_Transform(wires[i], toLocal, true).Shape());
            // The kernel's mitre offset comes back empty for some long concave
            // outlines at any distance.
            TopoDS_Wire off = bo_offset_wire(local, flip * amt);
            // An offset that lost a side no longer pairs up with the outline,
            // and the loft between them is some other solid. One with more is
            // a spline the kernel offset in pieces.
            TopTools_IndexedMapOfShape from;
            TopTools_IndexedMapOfShape to;
            TopExp::MapShapes(wires[i], TopAbs_EDGE, from);
            TopExp::MapShapes(off, TopAbs_EDGE, to);
            if (to.Extent() < from.Extent()) throw std::runtime_error("Taper_NotDone");
            TopoDS_Shape world = BRepBuilderAPI_Transform(off, toWorld, true).Shape();
            world = world.Moved(TopLoc_Location(lift));
            BRepOffsetAPI_ThruSections ts(true, false);
            ts.AddWire(wires[i]);
            ts.AddWire(TopoDS::Wire(world));
            ts.Build();
            solids.push_back(ts.Shape());
          }
          if (solids.size() == 1) {
            first = solids[0];
          } else {
            BoShape tools = bo_compound_new();
            for (size_t i = 1; i < solids.size(); ++i) bo_compound_add(*tools, solids[i]);
            first = *bo_boolean(solids[0], *tools, 1, true, 0.0, true);
          }
        }
      } catch (...) {
        first.Nullify();
      }
      first = bo_taper_mended(first);
      const bool held = fits(first);
      const int curve = dprism ? 0 : bo_outline_corner_curve(face);
      if (preferred && curve == 0 && held) return bo_own(first);
      TopoDS_Shape sharp = bo_prism_draft(face, along, rad);
      if (fits(sharp)) return bo_own(sharp);
      sharp = bo_prism_wedged(face, along, rad);
      if (fits(sharp)) return bo_own(sharp);
      bool rounded = dprism && held && bo_taper_rounded(first, base, along);
      if (curve == 0 && held && !rounded) return bo_own(first);
      for (int from = dprism && held ? 0 : 1; from < 2; ++from) {
        sharp = bo_prism_sharp(face, base, along, rad, from == 0 ? first : TopoDS_Shape(), rounded);
        if (fits(sharp)) return bo_own(sharp);
      }
      if (curve == 1 && held) return bo_own(first);
      throw std::runtime_error(rounded ? "Taper_Rounded" : "Taper_NotDone");)
}

inline bool bo_face_has_holes(const TopoDS_Shape &f) { return bo_count(f, 3) > 1; }

// --- revolve ----------------------------------------------------------------

// A profile written with rounded coordinates misses the axis by microns, and
// BRepSweep only closes a revolve on the axis within Precision::Confusion. So
// before revolving: a vertex within `tol` of the axis moves onto it, and an arc
// whose centre lies within `tol` of it is rebuilt with the centre exactly on
// it. Otherwise an arc meant as a sphere becomes a generic surface of
// revolution closing in a pole, and a tip ending just off the axis leaves a
// hair-thin tube there; both mesh badly in other importers, the tube as a hole
// in a STEP read back. The lines and arcs at a moved vertex are rebuilt through
// it, and a line left with no length is dropped. Null when nothing moved.
inline BoShape bo_snap_to_axis_(const TopoDS_Shape &s, const gp_Pnt &o, const gp_Dir &d, double tol) {
  const gp_Lin axis(o, d);
  const double conf = Precision::Confusion();
  TopTools_IndexedMapOfShape faces, verts, edges;
  TopExp::MapShapes(s, TopAbs_FACE, faces);
  TopExp::MapShapes(s, TopAbs_VERTEX, verts);
  TopExp::MapShapes(s, TopAbs_EDGE, edges);
  auto on_axis = [&](const gp_Pnt &p) { return o.Translated(gp_Vec(d) * gp_Vec(o, p).Dot(gp_Vec(d))); };
  auto in_faces = [&](const gp_Pnt &q) {
    for (int i = 1; i <= faces.Extent(); ++i) {
      BRepAdaptor_Surface sf(TopoDS::Face(faces(i)), false);
      if (sf.GetType() != GeomAbs_Plane || sf.Plane().Distance(q) > conf) return false;
    }
    return true;
  };
  auto snappable = [](const BRepAdaptor_Curve &c) {
    return c.GetType() == GeomAbs_Line || c.GetType() == GeomAbs_Circle;
  };

  // The vertices to move, onto one new vertex per point of the axis.
  std::vector<TopoDS_Vertex> from, to;
  for (int i = 1; i <= verts.Extent(); ++i) {
    const TopoDS_Vertex &v = TopoDS::Vertex(verts(i));
    const gp_Pnt p = BRep_Tool::Pnt(v);
    const double off = axis.Distance(p);
    if (off <= conf || off > tol) continue;
    const gp_Pnt q = on_axis(p);
    if (!in_faces(q)) continue;
    bool ok = true;
    for (int j = 1; j <= edges.Extent() && ok; ++j) {
      const TopoDS_Edge &e = TopoDS::Edge(edges(j));
      TopoDS_Vertex a, b;
      TopExp::Vertices(e, a, b);
      if ((a.IsSame(v) || b.IsSame(v)) && (BRep_Tool::IsClosed(e) || !snappable(BRepAdaptor_Curve(e)))) ok = false;
    }
    if (!ok) continue;
    TopoDS_Vertex nv;
    for (size_t k = 0; k < to.size() && nv.IsNull(); ++k)
      if (BRep_Tool::Pnt(to[k]).Distance(q) <= conf) nv = to[k];
    if (nv.IsNull()) nv = BRepBuilderAPI_MakeVertex(q).Vertex();
    from.push_back(v);
    to.push_back(nv);
  }
  auto moved = [&](const TopoDS_Vertex &v) {
    for (size_t k = 0; k < from.size(); ++k)
      if (from[k].IsSame(v)) return to[k];
    return v;
  };

  Handle(BRepTools_ReShape) re = new BRepTools_ReShape();
  std::vector<TopoDS_Edge> made;
  bool changed = false;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge e = TopoDS::Edge(edges(i).Oriented(TopAbs_FORWARD));
    if (BRep_Tool::Degenerated(e) || BRep_Tool::IsClosed(e)) continue;
    TopoDS_Vertex va = TopExp::FirstVertex(e), vb = TopExp::LastVertex(e);
    const TopoDS_Vertex na = moved(va), nb = moved(vb);
    const bool shifted = !na.IsSame(va) || !nb.IsSame(vb);
    BRepAdaptor_Curve c(e);
    if (shifted && na.IsSame(nb)) {
      re->Remove(e);
      changed = true;
      continue;
    }
    const gp_Pnt a = BRep_Tool::Pnt(na), b = BRep_Tool::Pnt(nb);
    TopoDS_Edge out;
    if (c.GetType() == GeomAbs_Line) {
      if (!shifted) continue;
      BRepBuilderAPI_MakeEdge mk(na, nb);
      if (!mk.IsDone()) continue;
      out = mk.Edge();
    } else if (c.GetType() == GeomAbs_Circle) {
      const gp_Circ circ = c.Circle();
      const double off = axis.Distance(circ.Location());
      const gp_Dir n = circ.Axis().Direction();
      const double den = 2.0 * gp_Vec(d).Dot(gp_Vec(a, b));
      bool centred = off > conf && off <= tol && circ.Axis().IsNormal(gp_Ax1(o, d), Precision::Angular()) &&
                     gp_Pln(circ.Location(), n).Distance(o) <= conf && std::abs(den) >= conf;
      gp_Pnt centre;
      if (centred) {
        centre = o.Translated(gp_Vec(d) * ((o.SquareDistance(b) - o.SquareDistance(a)) / den));
        centred = centre.Distance(circ.Location()) <= 10.0 * tol;
      }
      if (centred) {
        const gp_Circ snapped(gp_Ax2(centre, n, gp_Dir(gp_Vec(centre, a))), centre.Distance(a));
        double pb = ElCLib::Parameter(snapped, b);
        if (pb <= Precision::PConfusion()) pb += 2.0 * M_PI;
        BRepBuilderAPI_MakeEdge mk(new Geom_Circle(snapped), na, nb, 0.0, pb);
        if (!mk.IsDone()) continue;
        out = mk.Edge();
      } else if (shifted) {
        const gp_Pnt mid = c.Value(0.5 * (c.FirstParameter() + c.LastParameter()));
        GC_MakeArcOfCircle arc(a, mid, b);
        if (!arc.IsDone()) continue;
        BRepBuilderAPI_MakeEdge mk(arc.Value(), na, nb);
        if (!mk.IsDone()) continue;
        out = mk.Edge();
      } else {
        continue;
      }
    } else {
      continue;
    }
    re->Replace(e, out);
    made.push_back(out);
    changed = true;
  }
  if (!changed) return BoShape();
  TopoDS_Shape out = re->Apply(s);
  for (TopExp_Explorer fx(out, TopAbs_FACE); fx.More(); fx.Next()) {
    const TopoDS_Face &face = TopoDS::Face(fx.Current());
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
      for (const TopoDS_Edge &e : made) {
        if (ex.Current().IsSame(e)) BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(ex.Current()), face);
      }
    }
  }
  return bo_own(out);
}

inline BoShape bo_snap_to_axis(const TopoDS_Shape &s, double ox, double oy, double oz, double dx,
                               double dy, double dz, double tol) {
  BO_GUARD(return bo_snap_to_axis_(s, gp_Pnt(ox, oy, oz), gp_Dir(dx, dy, dz), tol);)
}

inline BoShape bo_revolve(const TopoDS_Shape &s, double ox, double oy, double oz, double dx,
                          double dy, double dz, double angleDeg) {
  BO_GUARD(BRepPrimAPI_MakeRevol mk(s, gp_Ax1(gp_Pnt(ox, oy, oz), gp_Dir(dx, dy, dz)),
                                    angleDeg * M_PI / 180.0, false);
           return bo_own(mk.Shape());)
}
