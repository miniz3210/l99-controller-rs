# Architecture (skeleton)

```
l99-core    pure data and geometry (layout, 12 units, skin parameters, Skin Pack)
l99-render  preview renderer (320 x 480), depends on l99-core
l99-fw      trust list, import checks, later image patching and flashing
l99-plugin  executable that hosts the OpenDeck plugin and the web Designer
```
Dependencies point one way: plugin -> render/fw -> core. `l99-core` has no dependencies.
No device access exists in this skeleton.
