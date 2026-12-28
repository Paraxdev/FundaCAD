#pragma once
// Hidden line removal for sketch projection (fundacad-geom::projection), the
// sequence the Python engine's `projection.py` `_project_silhouette` runs.

#include "rust/cxx.h"
#include <BRepLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Builder.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_HLRToShape.hxx>
#include <HLRBRep_PolyAlgo.hxx>
#include <HLRBRep_PolyHLRToShape.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include <memory>
#include <stdexcept>

// A compound of two compounds, the visible sharp edges (VCompound) then the
// visible outlines (OutLineVCompound), each edge given a 3D curve. The edges
// lie in the projector's own 2D frame, z = 0. frame is origin, normal, xdir.
inline std::unique_ptr<TopoDS_Shape> HLR_visible_outline(const TopoDS_Shape &shape, rust::Slice<const double> frame) {
  if (frame.size() < 9) throw std::invalid_argument("frame needs 9 values");
  if (shape.IsNull()) throw std::invalid_argument("null shape");
  gp_Ax2 ax2(gp_Pnt(frame[0], frame[1], frame[2]), gp_Dir(frame[3], frame[4], frame[5]),
             gp_Dir(frame[6], frame[7], frame[8]));
  Handle(HLRBRep_Algo) algo = new HLRBRep_Algo();
  algo->Add(shape);
  algo->Projector(HLRAlgo_Projector(ax2));
  algo->Update();
  algo->Hide();
  HLRBRep_HLRToShape hlr(algo);
  BRep_Builder bb;
  TopoDS_Compound out;
  bb.MakeCompound(out);
  TopoDS_Shape buckets[2] = {hlr.VCompound(), hlr.OutLineVCompound()};
  for (const TopoDS_Shape &bucket : buckets) {
    TopoDS_Compound part;
    bb.MakeCompound(part);
    if (!bucket.IsNull()) {
      for (TopExp_Explorer ex(bucket, TopAbs_EDGE); ex.More(); ex.Next()) {
        TopoDS_Edge e = TopoDS::Edge(ex.Current());
        BRepLib::BuildCurves3d(e);
        bb.Add(part, e);
      }
    }
    bb.Add(out, part);
  }
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(out));
}

inline gp_Ax2 hlr_frame(const TopoDS_Shape &shape, rust::Slice<const double> frame) {
  if (frame.size() < 9) throw std::invalid_argument("frame needs 9 values");
  if (shape.IsNull()) throw std::invalid_argument("null shape");
  return gp_Ax2(gp_Pnt(frame[0], frame[1], frame[2]), gp_Dir(frame[3], frame[4], frame[5]),
                gp_Dir(frame[6], frame[7], frame[8]));
}

// [visible sharp edges and outlines, visible smooth edges, hidden sharp edges and outlines].
template <class ToShape> std::unique_ptr<TopoDS_Shape> hlr_parts(ToShape &hlr, bool hidden) {
  const TopoDS_Shape none;
  const TopoDS_Shape buckets[3][2] = {
      {hlr.VCompound(), hlr.OutLineVCompound()},
      {hlr.Rg1LineVCompound(), none},
      {hidden ? hlr.HCompound() : none, hidden ? hlr.OutLineHCompound() : none},
  };
  BRep_Builder bb;
  TopoDS_Compound out;
  bb.MakeCompound(out);
  for (const auto &pair : buckets) {
    TopoDS_Compound part;
    bb.MakeCompound(part);
    for (const TopoDS_Shape &bucket : pair) {
      if (bucket.IsNull()) continue;
      for (TopExp_Explorer ex(bucket, TopAbs_EDGE); ex.More(); ex.Next()) {
        TopoDS_Edge e = TopoDS::Edge(ex.Current());
        BRepLib::BuildCurves3d(e);
        bb.Add(part, e);
      }
    }
    bb.Add(out, part);
  }
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(out));
}

inline std::unique_ptr<TopoDS_Shape> HLR_outline(const TopoDS_Shape &shape, rust::Slice<const double> frame,
                                                 bool hidden) {
  const gp_Ax2 ax2 = hlr_frame(shape, frame);
  Handle(HLRBRep_Algo) algo = new HLRBRep_Algo();
  algo->Add(shape);
  algo->Projector(HLRAlgo_Projector(ax2));
  algo->Update();
  algo->Hide();
  HLRBRep_HLRToShape hlr(algo);
  return hlr_parts(hlr, hidden);
}

// Meshes `shape` itself, so the caller hands in a copy.
inline std::unique_ptr<TopoDS_Shape> HLR_outline_mesh(const TopoDS_Shape &shape, rust::Slice<const double> frame,
                                                      bool hidden, double deflection, double angle) {
  const gp_Ax2 ax2 = hlr_frame(shape, frame);
  BRepMesh_IncrementalMesh(shape, deflection, false, angle, true);
  Handle(HLRBRep_PolyAlgo) algo = new HLRBRep_PolyAlgo();
  algo->Load(shape);
  algo->Projector(HLRAlgo_Projector(ax2));
  algo->Update();
  HLRBRep_PolyHLRToShape hlr;
  hlr.Update(algo);
  return hlr_parts(hlr, hidden);
}
