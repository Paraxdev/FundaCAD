// Created on: 2016-04-19
// Copyright (c) 2016 OPEN CASCADE SAS
// Created by: Oleg AGASHIN
//
// This file is part of Open CASCADE Technology software library.
//
// This library is free software; you can redistribute it and/or modify it under
// the terms of the GNU Lesser General Public License version 2.1 as published
// by the Free Software Foundation, with special exception defined in the file
// OCCT_LGPL_EXCEPTION.txt. Consult the file LICENSE_LGPL_21.txt included in OCCT
// distribution for complete text of the license and disclaimer of any warranty.
//
// Alternatively, this file may be used under the terms of Open CASCADE
// commercial license or contractual agreement.

#include <BRepMesh_MeshAlgoFactory.hxx>
#include <BRepMesh_SphereRangeSplitter.hxx>
#include <BRepMesh_CylinderRangeSplitter.hxx>
#include <BRepMesh_ConeRangeSplitter.hxx>
#include <BRepMesh_TorusRangeSplitter.hxx>
#include <BRepMesh_DelaunayBaseMeshAlgo.hxx>
#include <BRepMesh_DelaunayDeflectionControlMeshAlgo.hxx>
#include <BRepMesh_BoundaryParamsRangeSplitter.hxx>
#include <BRepMesh_ExtrusionRangeSplitter.hxx>
#include <BRepMesh_UndefinedRangeSplitter.hxx>

IMPLEMENT_STANDARD_RTTIEXT(BRepMesh_MeshAlgoFactory, IMeshTools_MeshAlgoFactory)

namespace
{
  struct BaseMeshAlgo
  {
    typedef BRepMesh_DelaunayBaseMeshAlgo Type;
  };

  template<class RangeSplitter>
  struct NodeInsertionMeshAlgo
  {
    typedef BRepMesh_DelaunayNodeInsertionMeshAlgo<RangeSplitter, BRepMesh_DelaunayBaseMeshAlgo> Type;
  };

  template<class RangeSplitter>
  struct DeflectionControlMeshAlgo
  {
    typedef BRepMesh_DelaunayDeflectionControlMeshAlgo<RangeSplitter, BRepMesh_DelaunayBaseMeshAlgo> Type;
  };

  // FundaCAD: the deflection control skips a triangle with a side of no length in space. On a face closed on itself
  // that is also a side that runs from the seam once around to the seam, so where the surface nodes leave a stretch
  // without one, the triangles across it stayed flat and the tube lost that piece. Such a side is split first.
  template<class RangeSplitter>
  class ClosedFaceMeshAlgo : public DeflectionControlMeshAlgo<RangeSplitter>::Type
  {
    typedef typename DeflectionControlMeshAlgo<RangeSplitter>::Type Base;

  protected:
    virtual void optimizeMesh (BRepMesh_Delaun& theMesher,
                               const Message_ProgressRange& theRange) Standard_OVERRIDE
    {
      for (Standard_Integer aPass = 1; aPass <= 11 && theRange.More(); ++aPass)
      {
        const Handle(IMeshData::ListOfPnt2d) aNodes = middlesOfClosedLinks();
        if (!this->insertNodes (aNodes, theMesher, Message_ProgressRange()))
        {
          break;
        }
      }
      Base::optimizeMesh (theMesher, theRange);
    }

  private:
    Handle(IMeshData::ListOfPnt2d) middlesOfClosedLinks() const
    {
      Handle(IMeshData::ListOfPnt2d) aMiddles =
        new IMeshData::ListOfPnt2d(new NCollection_IncAllocator(IMeshData::MEMORY_BLOCK_SIZE_HUGE));
      const Standard_Real aDeflection = this->getDFace()->GetDeflection();
      IMeshData::MapOfInteger aSeen;

      IMeshData::IteratorOfMapOfInteger aTriangleIt(this->getStructure()->ElementsOfDomain());
      for (; aTriangleIt.More(); aTriangleIt.Next())
      {
        const BRepMesh_Triangle& aTriangle = this->getStructure()->GetElement(aTriangleIt.Key());
        if (aTriangle.Movability() == BRepMesh_Deleted)
        {
          continue;
        }

        for (Standard_Integer i = 0; i < 3; ++i)
        {
          const BRepMesh_Edge& aLink = this->getStructure()->GetLink(aTriangle.myEdges[i]);
          if (aLink.Movability() == BRepMesh_Frontier || !aSeen.Add(aTriangle.myEdges[i]))
          {
            continue;
          }

          const BRepMesh_Vertex& aFirst = this->getStructure()->GetNode(aLink.FirstNode());
          const BRepMesh_Vertex& aLast  = this->getStructure()->GetNode(aLink.LastNode());
          const gp_Pnt& aPnt = this->getNodesMap()->Value(aFirst.Location3d());
          if (aPnt.SquareDistance(this->getNodesMap()->Value(aLast.Location3d())) >= 1.e-12)
          {
            continue;
          }

          // A side that rests in a pole comes back to its ends in the middle too.
          const gp_Pnt2d aMiddle = this->getRangeSplitter().Scale((aFirst.Coord() + aLast.Coord()) / 2., Standard_False);
          if (this->getRangeSplitter().Point(aMiddle).SquareDistance(aPnt) > aDeflection * aDeflection)
          {
            aMiddles->Append(aMiddle);
          }
        }
      }
      return aMiddles;
    }
  };
}

//=======================================================================
// Function: Constructor
// Purpose : 
//=======================================================================
BRepMesh_MeshAlgoFactory::BRepMesh_MeshAlgoFactory()
{
}

//=======================================================================
// Function: Destructor
// Purpose : 
//=======================================================================
BRepMesh_MeshAlgoFactory::~BRepMesh_MeshAlgoFactory()
{
}

//=======================================================================
// Function: GetAlgo
// Purpose : 
//=======================================================================
Handle(IMeshTools_MeshAlgo) BRepMesh_MeshAlgoFactory::GetAlgo(
  const GeomAbs_SurfaceType    theSurfaceType,
  const IMeshTools_Parameters& theParameters) const
{
  switch (theSurfaceType)
  {
  case GeomAbs_Plane:
    return theParameters.EnableControlSurfaceDeflectionAllSurfaces ?
      new DeflectionControlMeshAlgo<BRepMesh_DefaultRangeSplitter>::Type :
        (theParameters.InternalVerticesMode ?
         new NodeInsertionMeshAlgo<BRepMesh_DefaultRangeSplitter>::Type :
         new BaseMeshAlgo::Type);
    break;

  case GeomAbs_Sphere:
    return theParameters.EnableControlSurfaceDeflectionAllSurfaces ?
      new DeflectionControlMeshAlgo<BRepMesh_SphereRangeSplitter>::Type :
      new NodeInsertionMeshAlgo<BRepMesh_SphereRangeSplitter>::Type;
    break;

  case GeomAbs_Cylinder:
    return theParameters.EnableControlSurfaceDeflectionAllSurfaces ?
      new DeflectionControlMeshAlgo<BRepMesh_CylinderRangeSplitter>::Type :
        (theParameters.InternalVerticesMode ?
        new NodeInsertionMeshAlgo<BRepMesh_CylinderRangeSplitter>::Type :
        new BaseMeshAlgo::Type);
    break;

  case GeomAbs_Cone:
    return theParameters.EnableControlSurfaceDeflectionAllSurfaces ? 
      new DeflectionControlMeshAlgo<BRepMesh_ConeRangeSplitter>::Type :
      new NodeInsertionMeshAlgo<BRepMesh_ConeRangeSplitter>::Type;
    break;

  case GeomAbs_Torus:
    return theParameters.EnableControlSurfaceDeflectionAllSurfaces ?
      new DeflectionControlMeshAlgo<BRepMesh_TorusRangeSplitter>::Type :
      new NodeInsertionMeshAlgo<BRepMesh_TorusRangeSplitter>::Type;
    break;

  case GeomAbs_SurfaceOfRevolution:
    return new DeflectionControlMeshAlgo<BRepMesh_BoundaryParamsRangeSplitter>::Type;
    break;

  case GeomAbs_SurfaceOfExtrusion:
    return new DeflectionControlMeshAlgo<BRepMesh_ExtrusionRangeSplitter>::Type;
    break;

  case GeomAbs_BezierSurface:
  case GeomAbs_BSplineSurface:
    return new ClosedFaceMeshAlgo<BRepMesh_NURBSRangeSplitter>;
    break;

  case GeomAbs_OffsetSurface:
  case GeomAbs_OtherSurface:
  default:
    return new DeflectionControlMeshAlgo<BRepMesh_UndefinedRangeSplitter>::Type;
  }
}
