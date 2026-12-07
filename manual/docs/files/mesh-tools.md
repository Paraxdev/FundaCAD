# Clean up a mesh

An imported mesh, such as an STL, arrives as many small flat triangles. Three tools under Insert on the rail tidy it.

| Tool | What it does |
| --- | --- |
| Simplify Mesh | Merges the triangles that lie in one plane into bigger faces |
| Clean Up (U) | Merges faces that are nearly flat with each other, then joins the body into one clean piece |
| Compute All | Rebuilds every step from scratch |

Simplify Mesh and Clean Up are added at once as steps in the History. Each needs a body first.

Compute All changes nothing in the document. Use it when the model looks out of date.
