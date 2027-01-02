#pragma once
// XCAF documents for STEP: a writer that labels shapes with product names and
// colours (the Python engine reached it through build123d's `_create_xde` and
// `export_step`), and a reader that walks the product tree with names, colours
// and placements (the Python engine's `step_assembly.py` `read_assembly`).

#include "rust/cxx.h"
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <APIHeaderSection_MakeHeader.hxx>
#include <BinXCAFDrivers.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <IFSelect_WorkLibrary.hxx>
#include <IGESCAFControl_Reader.hxx>
#include <IGESControl_Controller.hxx>
#include <Interface_Static.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_Printer.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <OSD_FileSystem.hxx>
#include <PCDM_ReaderStatus.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <STEPCAFControl_Controller.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <STEPCAFControl_Writer.hxx>
#include <STEPControl_Controller.hxx>
#include <STEPControl_StepModelType.hxx>
#include <StepData_ConfParameters.hxx>
#include <StepData_StepModel.hxx>
#include <TCollection_AsciiString.hxx>
#include <TCollection_ExtendedString.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TDF_Label.hxx>
#include <TDF_LabelSequence.hxx>
#include <TDF_Tool.hxx>
#include <TDataStd_Name.hxx>
#include <TDocStd_Application.hxx>
#include <TDocStd_Document.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_DataMapOfShapeInteger.hxx>
#include <TopoDS_Shape.hxx>
#include <UnitsMethods_LengthUnit.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_ColorTool.hxx>
#include <XCAFDoc_ColorType.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_Editor.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <XSControl_WorkSession.hxx>
#include <bindings_common.hxx>
#include <step_loose.hxx>
#include <step_parallel.hxx>
#include <cctype>
#include <cmath>
#include <map>
#include <cstring>
#include <istream>
#include <memory>
#include <stdexcept>
#include <streambuf>
#include <string>
#include <vector>

// As bench.rs reads it, "0" is off.
inline bool step_bench_phases() {
  const char *set = std::getenv("FUNDACAD_BENCH_PHASES");
  return set != nullptr && std::strcmp(set, "0") != 0;
}

inline TDF_Label xcaf_referred(const TDF_Label &label) {
  if (!label.IsNull() && XCAFDoc_ShapeTool::IsReference(label)) {
    TDF_Label referred;
    if (XCAFDoc_ShapeTool::GetReferredShape(label, referred) && !referred.IsNull()) {
      return referred;
    }
  }
  return label;
}

inline void xcaf_quiet_messages() {
  const Message_SequenceOfPrinters &printers = Message::DefaultMessenger()->Printers();
  for (Message_SequenceOfPrinters::Iterator it(printers); it.More(); it.Next()) {
    it.Value()->SetTraceLevel(Message_Fail);
  }
}

class XcafStepWriter {
public:
  Handle(XCAFApp_Application) app;
  Handle(TDocStd_Document) doc;
  Handle(XCAFDoc_ShapeTool) shapes;
  Handle(XCAFDoc_ColorTool) colors;
  std::vector<TDF_Label> labels;

  XcafStepWriter() {
    app = XCAFApp_Application::GetApplication();
    app->NewDocument(TCollection_ExtendedString("MDTV-XCAF"), doc);
    XCAFDoc_DocumentTool::SetLengthUnit(doc, 0.001);
    shapes = XCAFDoc_DocumentTool::ShapeTool(doc->Main());
    colors = XCAFDoc_DocumentTool::ColorTool(doc->Main());
    XCAFDoc_ShapeTool::SetAutoNaming(true);
  }

  ~XcafStepWriter() {
    if (!doc.IsNull() && doc->IsOpened()) {
      app->Close(doc);
    }
  }
};

inline std::unique_ptr<XcafStepWriter> xcaf_step_writer_new() {
  return std::unique_ptr<XcafStepWriter>(new XcafStepWriter());
}

// A root when `parent` is negative, else a component of node `parent`. The
// name and colour go on the instance label and on the product it refers to,
// which is what keeps a STEP PRODUCT name. Returns the node index or -1.
inline int32_t xcaf_step_writer_add(XcafStepWriter &w, const TopoDS_Shape &shape, int32_t parent,
                                    rust::Str name, bool has_color, double r, double g, double b) {
  TDF_Label label;
  if (parent < 0) {
    label = w.shapes->AddShape(shape, false);
  } else {
    if (static_cast<size_t>(parent) >= w.labels.size()) {
      return -1;
    }
    TDF_Label owner = xcaf_referred(w.labels[parent]);
    if (owner.IsNull()) {
      return -1;
    }
    label = w.shapes->AddComponent(owner, shape);
  }
  if (label.IsNull()) {
    return -1;
  }
  w.labels.push_back(label);
  TDF_Label referred = xcaf_referred(label);
  if (name.size() > 0) {
    TCollection_ExtendedString text(std::string(name.data(), name.size()).c_str(), true);
    TDataStd_Name::Set(label, text);
    if (referred != label) {
      TDataStd_Name::Set(referred, text);
    }
  }
  if (has_color) {
    Quantity_Color color(r, g, b, Quantity_TOC_sRGB);
    w.colors->SetColor(label, color, XCAFDoc_ColorGen);
    if (referred != label) {
      w.colors->SetColor(referred, color, XCAFDoc_ColorGen);
    }
  }
  return static_cast<int32_t>(w.labels.size() - 1);
}

inline void xcaf_step_writer_write(XcafStepWriter &w, rust::Str header_name, rust::Str path) {
  w.shapes->UpdateAssemblies();
  xcaf_quiet_messages();
  Handle(XSControl_WorkSession) session = new XSControl_WorkSession();
  STEPCAFControl_Writer writer(session, false);
  writer.SetColorMode(true);
  writer.SetLayerMode(true);
  writer.SetNameMode(true);
  Handle(StepData_StepModel) model = writer.ChangeWriter().Model();
  APIHeaderSection_MakeHeader header(model);
  if (!header.IsDone()) {
    header = APIHeaderSection_MakeHeader(0);
    header.Apply(model);
  }
  if (header_name.size() > 0) {
    header.SetName(new TCollection_HAsciiString(std::string(header_name.data(), header_name.size()).c_str()));
  }
  header.SetOriginatingSystem(new TCollection_HAsciiString("FundaCAD"));
  STEPCAFControl_Controller::Init();
  STEPControl_Controller::Init();
  Interface_Static::SetIVal("write.surfacecurve.mode", 1);
  Interface_Static::SetIVal("write.precision.mode", 0);
  if (!writer.Transfer(w.doc, STEPControl_AsIs)) {
    throw std::runtime_error("the shapes could not be transferred to the STEP writer");
  }
  std::string file(path.data(), path.size());
  if (writer.Write(file.c_str()) != IFSelect_RetDone) {
    throw std::runtime_error("Failed to write STEP file");
  }
}

// -1 for no colour, else 0xRRGGBB in sRGB, rounded half to even as Python does.
inline int32_t xcaf_pack_srgb(const Quantity_ColorRGBA &rgba) {
  const Quantity_Color &linear = rgba.GetRGB();
  int32_t out = 0;
  for (double v : {linear.Red(), linear.Green(), linear.Blue()}) {
    double s = std::nearbyint(Quantity_Color::Convert_LinearRGB_To_sRGB(v) * 255.0);
    int32_t c = static_cast<int32_t>(s < 0.0 ? 0.0 : (s > 255.0 ? 255.0 : s));
    out = (out << 8) | c;
  }
  return out;
}

inline int32_t xcaf_label_color(const TDF_Label &label) {
  Quantity_ColorRGBA rgba;
  for (XCAFDoc_ColorType kind : {XCAFDoc_ColorSurf, XCAFDoc_ColorGen, XCAFDoc_ColorCurv}) {
    if (XCAFDoc_ColorTool::GetColor(label, kind, rgba)) {
      return xcaf_pack_srgb(rgba);
    }
  }
  return -1;
}

inline int32_t xcaf_shape_color(const Handle(XCAFDoc_ColorTool) &tool, const TopoDS_Shape &shape) {
  Quantity_ColorRGBA rgba;
  for (XCAFDoc_ColorType kind : {XCAFDoc_ColorSurf, XCAFDoc_ColorGen, XCAFDoc_ColorCurv}) {
    if (tool->GetColor(shape, kind, rgba)) {
      return xcaf_pack_srgb(rgba);
    }
  }
  return -1;
}

inline std::string xcaf_label_name(const TDF_Label &label) {
  Handle(TDataStd_Name) attr;
  if (label.FindAttribute(TDataStd_Name::GetID(), attr)) {
    TCollection_AsciiString utf8(attr->Get());
    return std::string(utf8.ToCString());
  }
  return std::string();
}

inline std::vector<TopoDS_Shape> xcaf_explore(const TopoDS_Shape &shape, TopAbs_ShapeEnum kind) {
  std::vector<TopoDS_Shape> out;
  for (TopExp_Explorer exp(shape, kind); exp.More(); exp.Next()) {
    out.push_back(exp.Current());
  }
  return out;
}

class StepAssembly {
public:
  struct Node {
    std::string name;
    int32_t parent;
    int32_t color;
  };
  struct Leaf {
    int32_t node;
    TopoDS_Shape shape;
    std::vector<int32_t> face_colors;
    int32_t solid_color;
    // "<product label entry>#<solid index>", with the product's own unplaced
    // solid and the placement that makes `shape` of it; empty for no solid.
    std::string product;
    TopoDS_Shape local;
    TopLoc_Location location;
  };
  // What sewing a product's loose faces left to say, about leaf `leaf` or, when
  // that is negative, about all of node `node`.
  struct Note {
    int32_t node;
    int32_t leaf;
    std::string text;
  };
  std::vector<Node> nodes;
  std::vector<Leaf> leaves;
  std::vector<TopoDS_Shape> roots;
  std::vector<Note> notes;
  bool is_assembly = false;
  // Solids of a STEP file given to other threads, and how many of them the result has from there.
  size_t ahead_planned = 0;
  size_t ahead_kept = 0;
};

struct StepAssemblyWalk {
  StepAssembly &tree;
  Handle(XCAFDoc_ShapeTool) shapes;
  Handle(XCAFDoc_ColorTool) colors;
  bool reads_faces;
  std::map<std::string, std::vector<std::vector<int32_t>>> face_cache;
  std::map<std::string, std::vector<int32_t>> solid_cache;
  std::map<std::string, StepLooseRepair> loose_cache;
  Message_ProgressScope *sewing = nullptr;
  // IGES has no products, its reader names each label after the shape type.
  bool drop_placeholder_names = false;
  // What did not close is said before anything else, a reader of one note
  // gets that one.
  size_t open_notes = 0;
  // Each instance of a shared product is placed in full, so the work grows with
  // the instance count, not the file size.
  static constexpr size_t max_instances = 200000;
  static constexpr size_t max_depth = 256;
  // The assemblies being expanded, from the root down to the current instance.
  std::vector<TDF_Label> path;

  static std::string entry(const TDF_Label &label) {
    TCollection_AsciiString e;
    TDF_Tool::Entry(label, e);
    return std::string(e.ToCString());
  }

  // The colours of a product's sub-shape labels. ColorTool::GetColor(shape) walks every top-level
  // label and adds one for each face it misses, quadratic in the faces of the file.
  static TopTools_DataMapOfShapeInteger sub_colors(const TDF_Label &referred) {
    TopTools_DataMapOfShapeInteger out;
    TDF_LabelSequence subs;
    XCAFDoc_ShapeTool::GetSubShapes(referred, subs);
    for (int i = 1; i <= subs.Length(); ++i) {
      int32_t c = xcaf_label_color(subs.Value(i));
      TopoDS_Shape s = XCAFDoc_ShapeTool::GetShape(subs.Value(i));
      if (c >= 0 && !s.IsNull() && !out.IsBound(s)) {
        out.Bind(s, c);
      }
    }
    return out;
  }

  static int32_t color_in(const TopTools_DataMapOfShapeInteger &colors, const TopoDS_Shape &s) {
    const int32_t *c = colors.Seek(s);
    return c != nullptr ? *c : -1;
  }

  // Per product, grouped by solid, empty when nothing on it is coloured.
  const std::vector<std::vector<int32_t>> &face_colors(const TDF_Label &referred) {
    std::string key = entry(referred);
    auto hit = face_cache.find(key);
    if (hit != face_cache.end()) {
      return hit->second;
    }
    std::vector<std::vector<int32_t>> out;
    if (reads_faces) {
      TopoDS_Shape shape = XCAFDoc_ShapeTool::GetShape(referred);
      std::vector<TopoDS_Shape> groups = xcaf_explore(shape, TopAbs_SOLID);
      if (groups.empty()) {
        groups.push_back(shape);
      }
      TopTools_DataMapOfShapeInteger by_shape = sub_colors(referred);
      bool colored = false;
      for (const TopoDS_Shape &g : groups) {
        std::vector<int32_t> row;
        for (const TopoDS_Shape &f : xcaf_explore(g, TopAbs_FACE)) {
          int32_t c = color_in(by_shape, f);
          colored = colored || c >= 0;
          row.push_back(c);
        }
        out.push_back(row);
      }
      if (!colored) {
        out.clear();
      }
    }
    return face_cache.emplace(key, out).first->second;
  }

  const std::vector<int32_t> &solid_colors(const TDF_Label &referred) {
    std::string key = entry(referred);
    auto hit = solid_cache.find(key);
    if (hit != solid_cache.end()) {
      return hit->second;
    }
    std::vector<int32_t> out;
    if (reads_faces) {
      TopoDS_Shape whole = XCAFDoc_ShapeTool::GetShape(referred);
      TopTools_DataMapOfShapeInteger by_shape = sub_colors(referred);
      for (const TopoDS_Shape &s : xcaf_explore(whole, TopAbs_SOLID)) {
        out.push_back(s.IsSame(whole) ? xcaf_label_color(referred) : color_in(by_shape, s));
      }
    }
    return solid_cache.emplace(key, out).first->second;
  }

  // Per product, so one placed many times is sewn once.
  const StepLooseRepair &loose(const TDF_Label &referred) {
    std::string key = entry(referred);
    auto hit = loose_cache.find(key);
    if (hit != loose_cache.end()) {
      return hit->second;
    }
    StepLooseRepair fixed;
    try {
      TopoDS_Shape whole = XCAFDoc_ShapeTool::GetShape(referred);
      TopTools_DataMapOfShapeInteger by_shape;
      int32_t own = -1;
      if (reads_faces) {
        by_shape = sub_colors(referred);
        own = xcaf_label_color(referred);
      }
      fixed = step_loose_repair(
          whole,
          [&](const TopoDS_Shape &s) { return !reads_faces ? -1 : s.IsSame(whole) ? own : color_in(by_shape, s); },
          *sewing);
    } catch (const Standard_Failure &) {
      fixed = StepLooseRepair();
    }
    return loose_cache.emplace(key, fixed).first->second;
  }

  std::string name_of(const TDF_Label &label) const {
    std::string name = xcaf_label_name(label);
    if (drop_placeholder_names) {
      std::string upper;
      for (char c : name) {
        upper.push_back(static_cast<char>(std::toupper(static_cast<unsigned char>(c))));
      }
      static const char *const kinds[] = {"COMPOUND", "COMPSOLID", "SOLID", "SHELL", "FACE",
                                          "WIRE", "EDGE", "VERTEX", "SHAPE"};
      for (const char *k : kinds) {
        if (upper == k) {
          return std::string();
        }
      }
    }
    return name;
  }

  // The sewn pieces of loose faces as leaves of node `index`, or false when
  // sewing changed nothing and the faces stay as they are.
  bool emit_repair(int32_t index, const StepLooseRepair &fixed, const std::string &key,
                   const TopLoc_Location &location) {
    int32_t first = static_cast<int32_t>(tree.leaves.size());
    for (size_t n = 0; n < fixed.notes.size(); ++n) {
      const auto &note = fixed.notes[n];
      StepAssembly::Note said{index, fixed.changed && note.first >= 0 ? first + note.first : -1, note.second};
      if (n == 0 && fixed.open) {
        tree.notes.insert(tree.notes.begin() + open_notes++, said);
      } else {
        tree.notes.push_back(said);
      }
    }
    if (fixed.changed) {
      for (size_t k = 0; k < fixed.pieces.size(); ++k) {
        const StepLoosePiece &piece = fixed.pieces[k];
        StepAssembly::Leaf leaf;
        leaf.node = index;
        leaf.shape = piece.shape.Moved(location);
        leaf.solid_color = piece.color;
        if (piece.solid) {
          leaf.product = key + "#" + std::to_string(k);
          leaf.local = piece.shape;
          leaf.location = location;
        }
        for (int32_t c : piece.face_colors) {
          if (c >= 0) {
            leaf.face_colors = piece.face_colors;
            break;
          }
        }
        tree.leaves.push_back(leaf);
      }
      return true;
    }
    return false;
  }

  void visit(const TDF_Label &label, int32_t parent, const TopLoc_Location &location) {
    if (sewing != nullptr && sewing->UserBreak()) {
      throw std::runtime_error("cancelled");
    }
    if (tree.nodes.size() >= max_instances || tree.leaves.size() >= max_instances) {
      throw std::runtime_error("this assembly has too many instances to import (more than " +
                               std::to_string(max_instances) + ")");
    }
    TDF_Label referred = label;
    if (XCAFDoc_ShapeTool::IsReference(label)) {
      referred = TDF_Label();
      XCAFDoc_ShapeTool::GetReferredShape(label, referred);
    }
    int32_t color = xcaf_label_color(label);
    if (color < 0) {
      color = xcaf_label_color(referred);
    }
    int32_t index = static_cast<int32_t>(tree.nodes.size());
    tree.nodes.push_back({name_of(referred) + std::string(1, '\0') + name_of(label), parent, color});

    if (XCAFDoc_ShapeTool::IsAssembly(referred)) {
      tree.is_assembly = true;
      TDF_LabelSequence components;
      XCAFDoc_ShapeTool::GetComponents(referred, components);
      for (const TDF_Label &open : path) {
        if (open == referred) {
          throw std::runtime_error("the file's assembly refers to itself");
        }
      }
      if (path.size() >= max_depth) {
        throw std::runtime_error("this assembly is nested too deep to import (more than " +
                                 std::to_string(max_depth) + " levels)");
      }
      path.push_back(referred);
      for (int i = 1; i <= components.Length(); ++i) {
        const TDF_Label &component = components.Value(i);
        visit(component, index, location * XCAFDoc_ShapeTool::GetLocation(component));
      }
      path.pop_back();
      return;
    }

    TopoDS_Shape shape = XCAFDoc_ShapeTool::GetShape(referred).Moved(location);
    std::vector<TopoDS_Shape> solids = xcaf_explore(shape, TopAbs_SOLID);
    if (solids.empty() && emit_repair(index, loose(referred), entry(referred), location)) {
      return;
    }
    const std::vector<std::vector<int32_t>> &by_solid = face_colors(referred);
    std::vector<int32_t> solid_cols;
    if (!solids.empty()) {
      solid_cols = solid_colors(referred);
    }
    std::vector<TopoDS_Shape> local;
    if (!solids.empty()) {
      local = xcaf_explore(XCAFDoc_ShapeTool::GetShape(referred), TopAbs_SOLID);
    } else {
      solids.push_back(shape);
    }
    for (size_t k = 0; k < solids.size(); ++k) {
      StepAssembly::Leaf leaf;
      leaf.node = index;
      leaf.shape = solids[k];
      leaf.solid_color = k < solid_cols.size() ? solid_cols[k] : -1;
      if (k < local.size()) {
        leaf.product = entry(referred) + "#" + std::to_string(k);
        leaf.local = local[k];
        leaf.location = location;
      }
      if (k < by_solid.size()) {
        bool any = false;
        for (int32_t c : by_solid[k]) {
          any = any || c >= 0;
        }
        if (any) {
          leaf.face_colors = by_solid[k];
        }
      }
      tree.leaves.push_back(leaf);
    }
  }
};

// The product tree of a transferred XCAF document. `iges` pools the free
// roots that hold no solid and no name of their own and sews them as one,
// since an IGES writer may put each face of a solid in a root of its own.
inline std::unique_ptr<StepAssembly> xcaf_assembly_walk(const Handle(TDocStd_Document) &doc,
                                                        Message_ProgressScope &whole, bool iges,
                                                        const char *format) {
  std::unique_ptr<StepAssembly> tree(new StepAssembly());
  StepAssemblyWalk walk{*tree, XCAFDoc_DocumentTool::ShapeTool(doc->Main()),
                        XCAFDoc_DocumentTool::ColorTool(doc->Main()), false, {}, {}};
  walk.drop_placeholder_names = iges;
  TDF_LabelSequence styled;
  walk.colors->GetColors(styled);
  walk.reads_faces = styled.Length() > 0;
  Message_ProgressScope sewing(whole.Next(1), "sewing", 1, true);
  walk.sewing = &sewing;
  step_heal_spent() = 0.0;
  step_loose_sew_spent() = 0.0;

  TDF_LabelSequence roots;
  walk.shapes->GetFreeShapes(roots);
  if (roots.Length() == 0) {
    throw std::runtime_error(std::string("the ") + format + " file contains no shapes");
  }
  std::vector<bool> pooled(roots.Length() + 1, false);
  BRep_Builder builder;
  TopoDS_Compound pool;
  builder.MakeCompound(pool);
  int pool_count = 0;
  if (iges) {
    for (int i = 1; i <= roots.Length(); ++i) {
      TDF_Label referred = xcaf_referred(roots.Value(i));
      TopoDS_Shape shape = XCAFDoc_ShapeTool::GetShape(roots.Value(i));
      if (!XCAFDoc_ShapeTool::IsAssembly(referred) && xcaf_explore(shape, TopAbs_SOLID).empty() &&
          !xcaf_explore(shape, TopAbs_FACE).empty() && walk.name_of(referred).empty()) {
        pooled[i] = true;
        for (const TopoDS_Shape &f : xcaf_explore(shape, TopAbs_FACE)) {
          builder.Add(pool, f);
        }
        ++pool_count;
      }
    }
    if (pool_count < 2) {
      std::fill(pooled.begin(), pooled.end(), false);
    }
  }
  bool pool_done = false;
  for (int i = 1; i <= roots.Length(); ++i) {
    const TDF_Label &label = roots.Value(i);
    // An IGES entity with a transformation is a free reference to its shape.
    TopLoc_Location location = iges && XCAFDoc_ShapeTool::IsReference(label) ? XCAFDoc_ShapeTool::GetLocation(label)
                                                                            : TopLoc_Location();
    TDF_Label referred = xcaf_referred(label);
    if (pooled[i]) {
      if (pool_done) {
        continue;
      }
      pool_done = true;
      int32_t index = static_cast<int32_t>(tree->nodes.size());
      tree->nodes.push_back({std::string(1, '\0'), -1, -1});
      StepLooseRepair fixed;
      try {
        fixed = step_loose_repair(
            pool, [&walk](const TopoDS_Shape &f) { return walk.reads_faces ? xcaf_shape_color(walk.colors, f) : -1; },
            sewing);
      } catch (const Standard_Failure &) {
        fixed = StepLooseRepair();
      }
      if (walk.emit_repair(index, fixed, "pool", location)) {
        tree->roots.push_back(fixed.whole());
      } else {
        StepAssembly::Leaf leaf;
        leaf.node = index;
        leaf.shape = pool;
        leaf.solid_color = -1;
        tree->leaves.push_back(leaf);
        tree->roots.push_back(pool);
      }
      continue;
    }
    walk.visit(label, -1, location);
    auto fixed = walk.loose_cache.find(StepAssemblyWalk::entry(referred));
    bool sewn = fixed != walk.loose_cache.end() && fixed->second.changed && !XCAFDoc_ShapeTool::IsAssembly(referred);
    tree->roots.push_back(sewn ? fixed->second.whole() : XCAFDoc_ShapeTool::GetShape(referred).Moved(location));
  }
  if (whole.UserBreak()) {
    throw std::runtime_error("cancelled");
  }
  if (iges) {
    // IGES colours entities, not parts, and OCCT 7.8 drops the colour of a
    // face its transfer rebuilt. A part most of whose faces share one colour is that colour.
    for (StepAssembly::Leaf &leaf : tree->leaves) {
      int32_t common = -1;
      size_t coloured = 0;
      for (int32_t c : leaf.face_colors) {
        coloured += c >= 0 ? 1 : 0;
        if (c >= 0 && common >= 0 && c != common) {
          common = -2;
          break;
        }
        if (c >= 0 && common == -1) {
          common = c;
        }
      }
      if (leaf.solid_color < 0 && common >= 0 && coloured * 2 > leaf.face_colors.size()) {
        leaf.solid_color = common;
      }
    }
  }
  if (step_bench_phases()) {
    std::fprintf(stderr, "[bench] step heal %.3f s, sew %.3f s\n", step_heal_spent(), step_loose_sew_spent());
  }
  size_t free_roots = iges ? 1 : static_cast<size_t>(roots.Length());
  if (tree->nodes.size() > free_roots || tree->leaves.size() > tree->nodes.size()) {
    tree->is_assembly = true;
  }
  return tree;
}

// The STEP parser takes no progress range, so its text is handed over in pieces
// and ends early once the job is cancelled, which the parser refuses at once.
class StepTextBuffer : public std::streambuf {
public:
  StepTextBuffer(std::istream &file, Message_ProgressScope &poll) : m_file(file), m_poll(poll), m_piece(1 << 18) {}

protected:
  int_type underflow() override {
    if (m_poll.UserBreak()) {
      return traits_type::eof();
    }
    m_file.read(m_piece.data(), static_cast<std::streamsize>(m_piece.size()));
    const std::streamsize got = m_file.gcount();
    if (got <= 0) {
      return traits_type::eof();
    }
    setg(m_piece.data(), m_piece.data(), m_piece.data() + got);
    return traits_type::to_int_type(*gptr());
  }

private:
  std::istream &m_file;
  Message_ProgressScope &m_poll;
  std::vector<char> m_piece;
};

struct StepReadCancelled {};

// Loading the parsed records polls nowhere else. What this throws is no
// Standard_Failure, which the loader would take for one bad record and read on.
class StepPolledModel : public StepData_StepModel {
public:
  explicit StepPolledModel(Message_ProgressScope &poll) : m_poll(&poll) {}

  void AddEntity(const Handle(Standard_Transient) & entity) override {
    if (m_poll != nullptr && (++m_added & 0x3ff) == 0 && m_poll->UserBreak()) {
      throw StepReadCancelled();
    }
    StepData_StepModel::AddEntity(entity);
  }

  void loaded() { m_poll = nullptr; }

private:
  Message_ProgressScope *m_poll;
  unsigned m_added = 0;
};

// STEPControl_Reader::ReadStream with that model in place of its own.
inline bool step_read_polled(STEPControl_Reader &reader, const std::string &name,
                             const StepData_ConfParameters &params, std::istream &text,
                             Message_ProgressScope &poll) {
  const Handle(XSControl_WorkSession) session = reader.WS();
  if (session->WorkLibrary().IsNull() || session->Protocol().IsNull()) {
    return false;
  }
  Handle(StepPolledModel) polled = new StepPolledModel(poll);
  polled->InternalParameters = params;
  polled->SetSourceCodePage(params.ReadCodePage);
  Handle(Interface_InterfaceModel) model = polled;
  try {
    OCC_CATCH_SIGNALS
    if (session->WorkLibrary()->ReadStream(name.c_str(), text, model, session->Protocol()) != 0) {
      return false;
    }
  } catch (const Standard_Failure &) {
    return false;
  } catch (const StepReadCancelled &) {
    return false;
  }
  polled->loaded();
  session->SetModel(model);
  session->SetLoadedFile(name.c_str());
  session->InitTransferReader(4);
  return true;
}

// `codepage` is a Resource_FormatType for the file's unescaped text, what
// `read.step.codepage` would say, without touching that global. `reading` is
// only polled, while the file is read, `progress` gets the transfer and walk.
inline std::unique_ptr<StepAssembly> step_assembly_read(rust::Str path, int32_t codepage,
                                                        const Message_ProgressRange &reading,
                                                        const Message_ProgressRange &progress) {
  std::string file(path.data(), path.size());
  Handle(TDocStd_Document) doc = new TDocStd_Document(TCollection_ExtendedString("XCAF"));
  auto reader = std::make_unique<STEPCAFControl_Reader>();
  reader->SetNameMode(true);
  reader->SetColorMode(true);
  reader->SetLayerMode(false);
  reader->SetPropsMode(false);
  reader->SetGDTMode(false);
  reader->SetMatMode(false);
  reader->SetViewMode(false);
  StepData_ConfParameters params;
  params.InitFromStatic();
  params.ReadCodePage = static_cast<Resource_FormatType>(codepage);
  auto t0 = std::chrono::steady_clock::now();
  auto secs = [](std::chrono::steady_clock::time_point a) {
    return std::chrono::duration<double>(std::chrono::steady_clock::now() - a).count();
  };
  bool timed = step_bench_phases();
  // No unwind semantics here: what a throw leaves behind is freed by hand first.
  bool read = false, stopped = false;
  {
    std::shared_ptr<std::istream> opened = OSD_FileSystem::DefaultFileSystem()->OpenIStream(
        TCollection_AsciiString(file.c_str()), std::ios::in | std::ios::binary);
    if (opened && opened->good()) {
      Message_ProgressScope poll(reading, "STEP text", 1);
      StepTextBuffer text(*opened, poll);
      std::istream stream(&text);
      read = step_read_polled(reader->ChangeReader(), file, params, stream, poll);
      stopped = poll.UserBreak();
    }
  }
  if (stopped || !read) {
    reader.reset();
    throw std::runtime_error(stopped ? "cancelled"
                                     : "could not read the STEP file (it may be truncated or not STEP)");
  }
  if (timed) {
    std::fprintf(stderr, "[bench] step ReadFile %.3f s\n", secs(t0));
  }
  t0 = std::chrono::steady_clock::now();
  // Sewing a product's loose faces polls the last of it, so a long one still
  // shows it is alive and stops on a cancel.
  Message_ProgressScope whole(progress, "STEP", 20);
  double rest = 19;
  size_t ahead_planned = 0, ahead_kept = 0;
  {
    if (whole.UserBreak()) {
      throw std::runtime_error("cancelled");
    }
    StepAhead ahead(reader->ChangeReader(), whole);
    ahead_planned = ahead.planned();
    if (ahead_planned > 0) {
      const double planned = secs(t0);
      if (!ahead.run(whole.Next(16))) {
        throw std::runtime_error("cancelled");
      }
      ahead_kept = ahead.bind();
      rest = 3;
      if (timed) {
        std::fprintf(stderr, "[bench] step ahead %zu of %zu solids, %.3f s, plan %.3f s\n", ahead_kept, ahead_planned,
                     secs(t0), planned);
      }
    }
  }
  if (!reader->Transfer(doc, whole.Next(rest))) {
    if (whole.UserBreak()) {
      throw std::runtime_error("cancelled");
    }
    throw std::runtime_error("the STEP file was read but contained no transferable shape");
  }
  if (timed) {
    std::fprintf(stderr, "[bench] step Transfer %.3f s\n", secs(t0));
  }
  // The parsed file is not needed past the transfer, and the walk copies and sews.
  reader.reset();
  t0 = std::chrono::steady_clock::now();
  auto walked = xcaf_assembly_walk(doc, whole, false, "STEP");
  if (timed) {
    std::fprintf(stderr, "[bench] step walk %.3f s\n", secs(t0));
  }
  walked->ahead_planned = ahead_planned;
  walked->ahead_kept = ahead_kept;
  return walked;
}

inline std::unique_ptr<StepAssembly> iges_assembly_read(rust::Str path, const Message_ProgressRange &progress) {
  std::string file(path.data(), path.size());
  IGESControl_Controller::Init();
  Handle(TDocStd_Document) doc = new TDocStd_Document(TCollection_ExtendedString("XCAF"));
  IGESCAFControl_Reader reader;
  reader.SetNameMode(true);
  reader.SetColorMode(true);
  reader.SetLayerMode(true);
  if (reader.ReadFile(file.c_str()) != IFSelect_RetDone) {
    throw std::runtime_error("could not read the IGES file (it may be truncated or not IGES)");
  }
  Message_ProgressScope whole(progress, "IGES", 20);
  if (!reader.Transfer(doc, whole.Next(19))) {
    if (whole.UserBreak()) {
      throw std::runtime_error("cancelled");
    }
    throw std::runtime_error("the IGES file was read but contained no transferable shape");
  }
  return xcaf_assembly_walk(doc, whole, true, "IGES");
}

// A fresh application per read keeps the XCAFApp singleton, which the STEP
// and IGES readers share, out of it. Opening from a stream skips CDF's
// LoadReferences, so the header's reference list never opens other files.
inline std::unique_ptr<StepAssembly> xbf_assembly_read(rust::Str path, const Message_ProgressRange &progress) {
  std::string file(path.data(), path.size());
  Handle(TDocStd_Application) app = new TDocStd_Application();
  BinXCAFDrivers::DefineFormat(app);
  Handle(TDocStd_Document) doc;
  Message_ProgressScope whole(progress, "XBF", 20);
  struct Closer {
    Handle(TDocStd_Application) &app;
    Handle(TDocStd_Document) &doc;
    ~Closer() {
      if (!doc.IsNull() && doc->IsOpened()) {
        app->Close(doc);
      }
    }
  } closer{app, doc};
  const std::string unreadable = "could not read the XBF file (it may be truncated or not an OCCT XBF document";
  std::shared_ptr<std::istream> stream =
      OSD_FileSystem::DefaultFileSystem()->OpenIStream(TCollection_AsciiString(file.c_str()), std::ios::in | std::ios::binary);
  if (!stream || !stream->good()) {
    throw std::runtime_error(unreadable + ")");
  }
  PCDM_ReaderStatus status = PCDM_RS_OpenError;
  try {
    status = app->Open(*stream, doc, whole.Next(19));
  } catch (const Standard_Failure &) {
    throw std::runtime_error(unreadable + ")");
  }
  if (status != PCDM_RS_OK || doc.IsNull()) {
    if (whole.UserBreak()) {
      throw std::runtime_error("cancelled");
    }
    throw std::runtime_error(unreadable + ", status " + std::to_string(static_cast<int>(status)) + ")");
  }
  if (!XCAFDoc_DocumentTool::IsXCAFDocument(doc)) {
    throw std::runtime_error("this XBF file holds no XCAF shapes");
  }
  Standard_Real mm = 1.0;
  if (XCAFDoc_DocumentTool::GetLengthUnit(doc, mm, UnitsMethods_LengthUnit_Millimeter) && mm > 0.0 &&
      std::abs(mm - 1.0) > 1e-9) {
    // Given the shape tool's own label, OCCT scales every product once. Root
    // by root, a product two roots share would be scaled twice.
    if (!XCAFDoc_Editor::RescaleGeometry(XCAFDoc_DocumentTool::ShapeTool(doc->Main())->Label(), mm)) {
      throw std::runtime_error("could not scale this XBF file to millimetres");
    }
  }
  std::unique_ptr<StepAssembly> tree = xcaf_assembly_walk(doc, whole, false, "XBF");
  // An XCAF document keeps each part as a free shape of its own, as IGES does,
  // so two of them are two parts rather than one body.
  if (tree->nodes.size() > 1) {
    tree->is_assembly = true;
  }
  return tree;
}

inline int32_t step_assembly_node_count(const StepAssembly &a) { return static_cast<int32_t>(a.nodes.size()); }
// The product label's name, a NUL, then the instance label's name, both UTF-8.
inline rust::Vec<uint8_t> step_assembly_node_names(const StepAssembly &a, int32_t i) {
  rust::Vec<uint8_t> out;
  for (char c : a.nodes.at(i).name) {
    out.push_back(static_cast<uint8_t>(c));
  }
  return out;
}
inline int32_t step_assembly_node_parent(const StepAssembly &a, int32_t i) { return a.nodes.at(i).parent; }
inline int32_t step_assembly_node_color(const StepAssembly &a, int32_t i) { return a.nodes.at(i).color; }
inline int32_t step_assembly_leaf_count(const StepAssembly &a) { return static_cast<int32_t>(a.leaves.size()); }
inline int32_t step_assembly_leaf_node(const StepAssembly &a, int32_t i) { return a.leaves.at(i).node; }
inline std::unique_ptr<TopoDS_Shape> step_assembly_leaf_shape(const StepAssembly &a, int32_t i) {
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(a.leaves.at(i).shape));
}
inline rust::Vec<int32_t> step_assembly_leaf_face_colors(const StepAssembly &a, int32_t i) {
  rust::Vec<int32_t> out;
  for (int32_t c : a.leaves.at(i).face_colors) {
    out.push_back(c);
  }
  return out;
}
inline int32_t step_assembly_leaf_solid_color(const StepAssembly &a, int32_t i) { return a.leaves.at(i).solid_color; }
inline int32_t step_assembly_root_count(const StepAssembly &a) { return static_cast<int32_t>(a.roots.size()); }
inline std::unique_ptr<TopoDS_Shape> step_assembly_root_shape(const StepAssembly &a, int32_t i) {
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(a.roots.at(i)));
}
inline bool step_assembly_is_assembly(const StepAssembly &a) { return a.is_assembly; }
inline size_t step_assembly_ahead_planned(const StepAssembly &a) { return a.ahead_planned; }
inline size_t step_assembly_ahead_kept(const StepAssembly &a) { return a.ahead_kept; }
inline int32_t step_edges_away(const TopoDS_Shape &shape, double limit, rust::Slice<double> widest) {
  double w = 0.0;
  int32_t n = step_heal_edges_away(shape, limit, w);
  if (widest.size() > 0) {
    widest[0] = w;
  }
  return n;
}
inline double step_widest_tolerance(const TopoDS_Shape &shape) { return step_heal_widest_tolerance(shape); }
inline void step_set_heal_budget(double seconds) { step_heal_budget_slot().store(seconds); }
inline int32_t step_assembly_note_count(const StepAssembly &a) { return static_cast<int32_t>(a.notes.size()); }
inline int32_t step_assembly_note_node(const StepAssembly &a, int32_t i) { return a.notes.at(i).node; }
inline int32_t step_assembly_note_leaf(const StepAssembly &a, int32_t i) { return a.notes.at(i).leaf; }
inline rust::String step_assembly_note_text(const StepAssembly &a, int32_t i) {
  return rust::String(a.notes.at(i).text);
}
inline rust::String step_assembly_leaf_product(const StepAssembly &a, int32_t i) {
  return rust::String(a.leaves.at(i).product);
}
inline std::unique_ptr<TopoDS_Shape> step_assembly_leaf_local(const StepAssembly &a, int32_t i) {
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(a.leaves.at(i).local));
}
inline std::unique_ptr<TopoDS_Shape> step_assembly_leaf_place(const StepAssembly &a, int32_t i,
                                                              const TopoDS_Shape &shape) {
  return std::unique_ptr<TopoDS_Shape>(new TopoDS_Shape(shape.Moved(a.leaves.at(i).location)));
}
