#pragma once
#include <BRepCheck_Analyzer.hxx>
#include <bindings_common.hxx>

inline bool BRepCheck_Analyzer_is_valid(const TopoDS_Shape &shape, bool geometry_checks, bool parallel,
                                        bool exact) {
  BRepCheck_Analyzer analyzer(shape, geometry_checks, parallel, exact);
  return analyzer.IsValid();
}

// The answer of a plain BRepCheck_Analyzer, found on all cores. It places every wire of a face against every
// other, so a body with a few faces of 200 holes takes half a second on one.
inline bool valid_shape(const TopoDS_Shape &shape) { return BRepCheck_Analyzer_is_valid(shape, true, true, false); }
