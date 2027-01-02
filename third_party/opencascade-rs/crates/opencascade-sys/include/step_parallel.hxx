#pragma once
// The solids of a parsed STEP file transferred on several threads ahead of the
// serial transfer, which takes what it finds bound and does the rest itself.

#include <BRepLib.hxx>
#include <Geom_Plane.hxx>
#include <HeaderSection_FileName.hxx>
#include <Interface_EntityIterator.hxx>
#include <Interface_Graph.hxx>
#include <Interface_HGraph.hxx>
#include <Message_Messenger.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <OSD_Parallel.hxx>
#include <OSD_ThreadPool.hxx>
#include <STEPControl_ActorRead.hxx>
#include <STEPControl_Reader.hxx>
#include <ShapeAlgo.hxx>
#include <ShapeBuild.hxx>
#include <ShapeExtend.hxx>
#include <ShapeProcess_OperLibrary.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <StepBasic_ProductDefinition.hxx>
#include <StepData_StepModel.hxx>
#include <StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx.hxx>
#include <StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext.hxx>
#include <StepGeom_Surface.hxx>
#include <StepRepr_HArray1OfRepresentationItem.hxx>
#include <StepRepr_MappedItem.hxx>
#include <StepRepr_ProductDefinitionShape.hxx>
#include <StepRepr_PropertyDefinition.hxx>
#include <StepRepr_RepresentationMap.hxx>
#include <StepRepr_ShapeAspect.hxx>
#include <StepRepr_ShapeRepresentationRelationship.hxx>
#include <StepShape_BrepWithVoids.hxx>
#include <StepShape_ClosedShell.hxx>
#include <StepShape_ConnectedFaceSet.hxx>
#include <StepShape_Face.hxx>
#include <StepShape_HArray1OfFace.hxx>
#include <StepShape_HArray1OfOrientedClosedShell.hxx>
#include <StepShape_HArray1OfShell.hxx>
#include <StepShape_ManifoldSolidBrep.hxx>
#include <StepShape_NonManifoldSurfaceShapeRepresentation.hxx>
#include <StepShape_OpenShell.hxx>
#include <StepShape_OrientedClosedShell.hxx>
#include <StepShape_ShapeDefinitionRepresentation.hxx>
#include <StepShape_ShapeRepresentation.hxx>
#include <StepShape_Shell.hxx>
#include <StepShape_ShellBasedSurfaceModel.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TransferBRep.hxx>
#include <Transfer_Binder.hxx>
#include <Transfer_TransientProcess.hxx>
#include <UnitsMethods.hxx>
#include <XSAlgo.hxx>
#include <XSAlgo_AlgoContainer.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_WorkSession.hxx>
#include <algorithm>
#include <set>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <vector>

class StepAhead {
public:
  StepAhead(STEPControl_Reader &reader, const Message_ProgressScope &progress) : m_session(reader.WS()) {
    try {
      OCC_CATCH_SIGNALS
      plan(progress);
    } catch (const Standard_Failure &) {
      m_jobs.clear();
    }
  }

  size_t planned() const { return m_jobs.size(); }

  // False once the job is cancelled. What a job could not do is left to the serial transfer.
  bool run(const Message_ProgressRange &progress) {
    double faces = 0.0;
    for (const Job &job : m_jobs) {
      faces += job.faces;
    }
    Message_ProgressScope whole(progress, "STEP solids", faces);
    std::vector<Message_ProgressRange> ranges;
    ranges.reserve(m_jobs.size());
    for (const Job &job : m_jobs) {
      ranges.push_back(whole.Next(job.faces));
    }
    // OCCT fills some tables on their first use and without a lock, a light solid alone does that.
    transfer(m_jobs.back(), ranges.back());
    OSD_Parallel::For(0, static_cast<int>(m_jobs.size()) - 1, [&](int i) { transfer(m_jobs[i], ranges[i]); });
    return !whole.UserBreak() && std::all_of(m_jobs.begin(), m_jobs.end(), [](const Job &job) {
      return !job.done.IsNull();
    });
  }

  size_t bind() {
    std::unordered_map<Key, int> bound;
    for (const Job &job : m_jobs) {
      for (int i = 1; i <= job.done->NbMapped(); ++i) {
        if (has_result(job, i)) {
          ++bound[job.done->Mapped(i).get()];
        }
      }
    }
    const Handle(Transfer_TransientProcess) whole = m_session->TransferReader()->TransientProcess();
    size_t kept = 0;
    for (Job &job : m_jobs) {
      // Solids that share a curve or a face must share one object, as the serial transfer makes them.
      bool alone = !TransferBRep::ShapeResult(job.done, job.item).IsNull();
      for (int i = 1; alone && i <= job.done->NbMapped(); ++i) {
        const Key entity = job.done->Mapped(i).get();
        alone = !has_result(job, i) || (bound[entity] == 1 && only_checked(entity, job));
      }
      for (int i = 1; alone && i <= job.done->NbMapped(); ++i) {
        if (has_result(job, i)) {
          whole->Bind(job.done->Mapped(i), job.done->MapItem(i));
        }
      }
      kept += alone ? 1 : 0;
      job.done.Nullify();
    }
    return kept;
  }

private:
  using Key = const Standard_Transient *;

  struct Job {
    Handle(StepRepr_RepresentationItem) item;
    Handle(StepShape_ShapeRepresentation) listed;
    Handle(StepShape_ShapeRepresentation) alone;
    int faces = 1;
    Handle(Transfer_TransientProcess) done;
  };

  bool has_result(const Job &job, int i) const {
    const Handle(Transfer_Binder) binder = job.done->MapItem(i);
    return !binder.IsNull() && binder->HasResult() && job.done->Mapped(i) != job.alone;
  }

  void transfer(Job &job, const Message_ProgressRange &range) const {
    if (range.UserBreak()) {
      return;
    }
    job.done = new Transfer_TransientProcess(std::max(100, job.faces * 8));
    Handle(Message_Messenger) quiet = new Message_Messenger();
    quiet->ChangePrinters().Clear();
    job.done->SetMessenger(quiet);
    job.done->SetModel(m_session->Model());
    job.done->SetGraph(m_session->HGraph());
    job.done->SetErrorHandle(Standard_True);
    try {
      OCC_CATCH_SIGNALS
      // An actor holds the units and the precision of the solid it is at.
      Handle(STEPControl_ActorRead) actor = new STEPControl_ActorRead(m_session->Model());
      actor->Transfer(job.alone, job.done, range);
    } catch (...) {
    }
  }

  // Whether the serial transfer meets `entity` outside the job's solid only to check its product by it.
  bool only_checked(Key entity, const Job &job) const {
    const auto met = m_met.find(entity);
    if (met == m_met.end()) {
      return true;
    }
    const auto shapes = m_shapes.find(job.listed.get());
    return met->second != nullptr && shapes != m_shapes.end() && shapes->second.count(met->second) != 0;
  }

  // A file can list a product's solids and faces again under a shape aspect, for validation
  // properties. `shape` is the product's, null when the entity is met for any other reason.
  void meet(const Handle(Standard_Transient) & start, Key shape, const std::unordered_map<Key, size_t> &taken) {
    const Interface_Graph &graph = m_session->Graph();
    std::vector<Handle(Standard_Transient)> open{start};
    while (!open.empty()) {
      const Handle(Standard_Transient) entity = open.back();
      open.pop_back();
      if (entity.IsNull() || entity->IsKind(STANDARD_TYPE(StepRepr_Representation)) ||
          entity->IsKind(STANDARD_TYPE(StepRepr_RepresentationMap)) ||
          entity->IsKind(STANDARD_TYPE(StepGeom_Surface))) {
        continue;
      }
      const auto met = m_met.emplace(entity.get(), shape);
      if (!met.second) {
        if (met.first->second == shape || met.first->second == nullptr) {
          continue;
        }
        met.first->second = nullptr;
      }
      if (taken.count(entity.get()) != 0) {
        continue;
      }
      Interface_EntityIterator parts = graph.Shareds(entity);
      for (parts.Start(); parts.More(); parts.Next()) {
        open.push_back(parts.Value());
      }
    }
  }

  static bool has_units(const Handle(StepRepr_Representation) & rep) {
    const Handle(StepRepr_RepresentationContext) context = rep->ContextOfItems();
    const auto plain =
        Handle(StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)::DownCast(context);
    const auto exact = Handle(StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx)::DownCast(context);
    return (!plain.IsNull() && !plain->GlobalUnitAssignedContext().IsNull()) ||
           (!exact.IsNull() && !exact->GlobalUnitAssignedContext().IsNull());
  }

  static std::set<Handle(StepShape_ConnectedFaceSet)> shells_of(const Handle(StepRepr_RepresentationItem) & item) {
    std::set<Handle(StepShape_ConnectedFaceSet)> shells;
    auto add = [&shells](const Handle(StepShape_ConnectedFaceSet) & shell) {
      const auto turned = Handle(StepShape_OrientedClosedShell)::DownCast(shell);
      const Handle(StepShape_ConnectedFaceSet) faces = turned.IsNull() ? shell : turned->ClosedShellElement();
      if (!faces.IsNull() && !faces->CfsFaces().IsNull()) {
        shells.insert(faces);
      }
    };
    if (const auto solid = Handle(StepShape_ManifoldSolidBrep)::DownCast(item)) {
      add(solid->Outer());
    }
    const auto hollow = Handle(StepShape_BrepWithVoids)::DownCast(item);
    for (int i = 1; !hollow.IsNull() && !hollow->Voids().IsNull() && i <= hollow->NbVoids(); ++i) {
      add(hollow->VoidsValue(i));
    }
    const auto sheet = Handle(StepShape_ShellBasedSurfaceModel)::DownCast(item);
    for (int i = 1; !sheet.IsNull() && !sheet->SbsmBoundary().IsNull() && i <= sheet->NbSbsmBoundary(); ++i) {
      const StepShape_Shell shell = sheet->SbsmBoundaryValue(i);
      add(shell.OpenShell());
      add(shell.ClosedShell());
    }
    return shells;
  }

  // The jobs whose solids have a shell or a face in common, each would build all of it again.
  std::set<const Job *> sharing() {
    std::set<const Job *> found;
    std::unordered_map<Key, const Job *> owner;
    const auto claim = [&](Key part, const Job &job) {
      const auto first = owner.emplace(part, &job);
      if (first.first->second != &job) {
        found.insert({&job, first.first->second});
      }
      return first.second;
    };
    for (Job &job : m_jobs) {
      int faces = 0;
      for (const Handle(StepShape_ConnectedFaceSet) & shell : shells_of(job.item)) {
        if (!claim(shell.get(), job)) {
          continue;
        }
        faces += shell->NbCfsFaces();
        for (int i = 1; i <= shell->NbCfsFaces(); ++i) {
          claim(shell->CfsFacesValue(i).get(), job);
        }
      }
      job.faces = std::max(1, faces);
    }
    return found;
  }

  bool faces_only_checked(const Job &job) const {
    for (const Handle(StepShape_ConnectedFaceSet) & shell : shells_of(job.item)) {
      for (int i = 1; i <= shell->NbCfsFaces(); ++i) {
        if (!only_checked(shell->CfsFacesValue(i).get(), job)) {
          return false;
        }
      }
    }
    return true;
  }

  static bool is_ideas(const Handle(StepData_StepModel) & model) {
    Interface_EntityIterator header = model->Header();
    for (header.Start(); header.More(); header.Next()) {
      const auto name = Handle(HeaderSection_FileName)::DownCast(header.Value());
      if (!name.IsNull() && !name->PreprocessorVersion().IsNull() &&
          name->PreprocessorVersion()->Search("I-DEAS") != -1) {
        return true;
      }
    }
    return false;
  }

  void plan(const Message_ProgressScope &progress) {
    const auto model = Handle(StepData_StepModel)::DownCast(m_session->Model());
    if (model.IsNull() || OSD_ThreadPool::DefaultPool()->NbThreads() < 2 || is_ideas(model)) {
      return;
    }
    std::vector<Handle(StepShape_ShapeRepresentation)> reps;
    std::unordered_map<Key, std::vector<Handle(StepShape_ShapeRepresentation)>> related;
    std::unordered_map<Key, std::set<Key>> aspects;
    std::vector<std::pair<Handle(StepShape_ShapeRepresentation), Key>> open;
    for (int i = 1; i <= model->NbEntities(); ++i) {
      const Handle(Standard_Transient) entity = model->Value(i);
      if (const auto rep = Handle(StepShape_ShapeRepresentation)::DownCast(entity)) {
        reps.push_back(rep);
      } else if (entity->DynamicType() == STANDARD_TYPE(StepRepr_ShapeRepresentationRelationship)) {
        const auto pair = Handle(StepRepr_ShapeRepresentationRelationship)::DownCast(entity);
        const auto one = Handle(StepShape_ShapeRepresentation)::DownCast(pair->Rep1());
        const auto two = Handle(StepShape_ShapeRepresentation)::DownCast(pair->Rep2());
        if (!one.IsNull() && !two.IsNull()) {
          related[one.get()].push_back(two);
          related[two.get()].push_back(one);
        }
      } else if (const auto shown = Handle(StepShape_ShapeDefinitionRepresentation)::DownCast(entity)) {
        const auto rep = Handle(StepShape_ShapeRepresentation)::DownCast(shown->UsedRepresentation());
        const Handle(StepRepr_PropertyDefinition) property = shown->Definition().PropertyDefinition();
        if (rep.IsNull() || property.IsNull()) {
          continue;
        }
        if (property->IsKind(STANDARD_TYPE(StepRepr_ProductDefinitionShape)) &&
            !property->Definition().ProductDefinition().IsNull()) {
          open.emplace_back(rep, property.get());
        } else {
          const Handle(StepRepr_ShapeAspect) aspect = property->Definition().ShapeAspect();
          aspects[rep.get()].insert(aspect.IsNull() ? nullptr : aspect->OfShape().get());
        }
      }
    }

    // What a product, its relationships and its mapped items lead to is what the serial transfer reaches.
    // Many products on one much related representation reach every pair of the two, a real file stays far below.
    size_t left = 4 * static_cast<size_t>(model->NbEntities());
    const auto too_many = [&left](size_t steps) {
      left -= std::min(left, steps);
      return left == 0;
    };
    while (!open.empty()) {
      if (progress.UserBreak()) {
        throw std::runtime_error("cancelled");
      }
      const auto at = open.back();
      open.pop_back();
      std::vector<Handle(StepShape_ShapeRepresentation)> own{at.first};
      const auto others = related.find(at.first.get());
      if (others != related.end()) {
        if (too_many(others->second.size())) {
          return;
        }
        own.insert(own.end(), others->second.begin(), others->second.end());
      }
      for (const Handle(StepShape_ShapeRepresentation) & rep : own) {
        if (!m_shapes[rep.get()].insert(at.second).second && rep != at.first) {
          continue;
        }
        if (progress.UserBreak()) {
          throw std::runtime_error("cancelled");
        }
        if (too_many(1 + (rep->Items().IsNull() ? 0 : rep->NbItems()))) {
          return;
        }
        for (int i = 1; !rep->Items().IsNull() && i <= rep->NbItems(); ++i) {
          const auto copy = Handle(StepRepr_MappedItem)::DownCast(rep->ItemsValue(i));
          if (copy.IsNull() || copy->MappingSource().IsNull()) {
            continue;
          }
          const auto source =
              Handle(StepShape_ShapeRepresentation)::DownCast(copy->MappingSource()->MappedRepresentation());
          if (!source.IsNull() && m_mapped.insert({source.get(), at.second}).second) {
            open.emplace_back(source, at.second);
          }
        }
      }
    }

    std::unordered_map<Key, size_t> taken;
    std::set<Key> twice;
    for (const Handle(StepShape_ShapeRepresentation) & rep : reps) {
      if (m_shapes.count(rep.get()) == 0 || rep->Items().IsNull() || !has_units(rep) ||
          rep->IsKind(STANDARD_TYPE(StepShape_NonManifoldSurfaceShapeRepresentation))) {
        continue;
      }
      for (int i = 1; i <= rep->NbItems(); ++i) {
        const Handle(StepRepr_RepresentationItem) item = rep->ItemsValue(i);
        if (item.IsNull() || !(item->IsKind(STANDARD_TYPE(StepShape_ManifoldSolidBrep)) ||
                               item->IsKind(STANDARD_TYPE(StepShape_ShellBasedSurfaceModel)))) {
          continue;
        }
        if (!taken.emplace(item.get(), m_jobs.size()).second) {
          twice.insert(item.get());
          continue;
        }
        Job job;
        job.item = item;
        job.listed = rep;
        m_jobs.push_back(job);
      }
    }
    if (m_jobs.size() < 2) {
      m_jobs.clear();
      return;
    }
    for (const Key item : twice) {
      taken.erase(item);
    }
    // First the solids met again elsewhere, then what the ones left to the serial transfer consist of.
    for (int pass = 0; pass < 2; ++pass) {
      for (const Handle(StepShape_ShapeRepresentation) & rep : reps) {
        const auto aspect = aspects.find(rep.get());
        const bool checks = aspect != aspects.end() && aspect->second.size() == 1 && m_shapes.count(rep.get()) == 0;
        const Key shape = checks ? *aspect->second.begin() : nullptr;
        for (int i = 1; !rep->Items().IsNull() && i <= rep->NbItems(); ++i) {
          const Handle(StepRepr_RepresentationItem) item = rep->ItemsValue(i);
          const auto job = taken.find(item.get());
          if (pass == 0 && job != taken.end() && m_jobs[job->second].listed != rep) {
            meet(item, shape, taken);
            if (!only_checked(item.get(), m_jobs[job->second])) {
              taken.erase(job);
              m_met.erase(item.get());
            }
          } else if (pass == 1 && job == taken.end()) {
            meet(item, shape, taken);
          }
        }
      }
    }
    // A mesh of a solid can name its faces, such a one is left to the serial transfer before it costs time.
    const std::set<const Job *> shared = sharing();
    for (const Job &job : m_jobs) {
      const bool free = shared.count(&job) == 0 && only_checked(job.item.get(), job) && faces_only_checked(job);
      if (!free && taken.erase(job.item.get()) != 0) {
        m_met.erase(job.item.get());
        meet(job.item, nullptr, taken);
      }
    }
    m_jobs.erase(
        std::remove_if(m_jobs.begin(), m_jobs.end(), [&taken](const Job &j) { return taken.count(j.item.get()) == 0; }),
        m_jobs.end());
    if (m_jobs.size() < 2) {
      m_jobs.clear();
      return;
    }
    std::stable_sort(m_jobs.begin(), m_jobs.end(), [](const Job &a, const Job &b) { return a.faces > b.faces; });
    for (Job &job : m_jobs) {
      // Alone in a representation of its own, a bare solid would look for its units all over the file.
      Handle(StepRepr_HArray1OfRepresentationItem) items = new StepRepr_HArray1OfRepresentationItem(1, 1);
      items->SetValue(1, job.item);
      job.alone = new StepShape_ShapeRepresentation();
      job.alone->Init(job.listed->Name(), items, job.listed->ContextOfItems());
    }

    XSAlgo::AlgoContainer()->PrepareForTransfer();
    model->SetLocalLengthUnit(UnitsMethods::GetCasCadeLengthUnit());
    m_session->TransferReader()->BeginTransfer();
    ShapeAlgo::Init();
    ShapeExtend::Init();
    ShapeBuild::PlaneXOY();
    BRepLib::Plane();
    ShapeProcess_OperLibrary::Init();
  }

  Handle(XSControl_WorkSession) m_session;
  std::vector<Job> m_jobs;
  // The products a representation is the shape of, and those a mapped one was followed for.
  std::unordered_map<Key, std::set<Key>> m_shapes;
  std::set<std::pair<Key, Key>> m_mapped;
  std::unordered_map<Key, Key> m_met;
};
