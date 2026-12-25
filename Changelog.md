# Changelog

## [0.2.2](https://github.com/8gears/svgmark/compare/v0.2.1...v0.2.2) (2026-12-25)


### Documentation

* drop the notes that the registry is not live yet ([#12](https://github.com/8gears/svgmark/issues/12)) ([e5c7765](https://github.com/8gears/svgmark/commit/e5c77658859a3816b68eacc2ddf96eae9ece7d94))

## [0.2.1](https://github.com/8gears/svgmark/compare/v0.2.0...v0.2.1) (2026-12-22)


### Bug Fixes

* **core:** drop control characters that made the SVG invalid ([21fc11f](https://github.com/8gears/svgmark/commit/21fc11f30974ebb18c6579fbc6db68ec5487cd97))
* **release:** serve the binaries with checksums from the registry ([#8](https://github.com/8gears/svgmark/issues/8)) ([d9cbe9a](https://github.com/8gears/svgmark/commit/d9cbe9a25b5975f5067922c2bfa59df868571149))

## [0.2.0](https://github.com/8gears/svgmark/compare/v0.1.0...v0.2.0) (2026-12-22)


### Features

* publish images, binaries and crates to 8gears.container-registry.com ([#7](https://github.com/8gears/svgmark/issues/7)) ([b0a4dc1](https://github.com/8gears/svgmark/commit/b0a4dc1917266946f0cd5a6f8ab492c7e4c59dc6))


### Bug Fixes

* **deps:** bump serde to 1.0.230 ([9a45b0f](https://github.com/8gears/svgmark/commit/9a45b0f5f229dd9d83a903d325174917c40ba47a))


### Documentation

* **site:** add a split-screen editor that renders in the browser ([bb75562](https://github.com/8gears/svgmark/commit/bb7556210f5d778bb576ff690c8022b8ed6d61b6))

## 0.1.0 (2026-12-08)


### Features

* **animate:** flow, draw and pulse per arrow, back and forth on two heads ([#4](https://github.com/8gears/svgmark/issues/4)) ([9d09572](https://github.com/8gears/svgmark/commit/9d09572297f2a2190c917eff52a76c7ad08dad90))
* **animation:** draw once with `draw 3s once` ([ddf4cf2](https://github.com/8gears/svgmark/commit/ddf4cf2ea5d4a6bfc9fcff19837cc2d198346d7d))
* **cli:** svgmark md renders diagrams in Markdown files ([852c557](https://github.com/8gears/svgmark/commit/852c55761b9eb3fb4f07f5516fec70aed5c8dcaa))
* **legend:** per-class animate in color entries ([2042c1b](https://github.com/8gears/svgmark/commit/2042c1ba12d374c672096a17782aef2818e4a0b0))
* named styles, legend settings, OKLCH colors and animation ([#3](https://github.com/8gears/svgmark/issues/3)) ([5ae9cfb](https://github.com/8gears/svgmark/commit/5ae9cfb7f0ae2be13f1253cae245a9190fb7a727))
* svgmark, svgbob with color tags, hand-drawn rendering and a render service ([f1430d0](https://github.com/8gears/svgmark/commit/f1430d0b30df79fcc4997c8259a79e8057bbbe91))


### Bug Fixes

* **animation:** a fork flows from its stem into both branches ([7ca8739](https://github.com/8gears/svgmark/commit/7ca87394471ae1aa7f87d429cfcad0dd72ea6cea))
* **animation:** a gap between dashes is no stem of a T ([db7e3f8](https://github.com/8gears/svgmark/commit/db7e3f8309e3ee22c5fae06405bc33ca59331b86))
* **animation:** keep the pieces of a cut line in its place ([71a0a76](https://github.com/8gears/svgmark/commit/71a0a76f37e2ed0ccd3ab8114fd4ac7fcdca4d49))
* **deps:** update serde_json for RUSTSEC-2026-0649 and 0650, pin-project-lite for a yank ([da281f5](https://github.com/8gears/svgmark/commit/da281f5d560f1ac43d365e531eb7e13777c6e54b))
* **legend:** reject a bare trailing slash, last class entry wins, docs ([d37d230](https://github.com/8gears/svgmark/commit/d37d23065804381901b6a8f015aff6a8bbf83b95))
* **render:** a line leaving a box starts past the box's stroke ([517af09](https://github.com/8gears/svgmark/commit/517af091e0833ebe7fc0efd6812dd72779e0c799))
* **render:** an arrowhead ends on the outer side of the edge it points at ([e1f4a58](https://github.com/8gears/svgmark/commit/e1f4a58a66b6ebe362ff13e08289988944844923))
* **render:** arrowhead tips end flush with the edge they point at ([cfce8d4](https://github.com/8gears/svgmark/commit/cfce8d416a4d3a466258111129f0ff027e869dfc))
* **render:** arrows reach the box they point at; hand-drawn arrowheads ([8902bf0](https://github.com/8gears/svgmark/commit/8902bf003b91cd2bc8820bf0d8bbd959b980aff2))


### Documentation

* **legend:** both no-fill spellings of a class animate ([6cfc0f2](https://github.com/8gears/svgmark/commit/6cfc0f2d09380adb311ce27ff579e479459c0567))
* match the README intro to the site, title-case the headline ([edee164](https://github.com/8gears/svgmark/commit/edee164b7ac1c5d307231c23f2f58612f46b54ea))
* **readme:** show the example image above its source ([9f1f5fe](https://github.com/8gears/svgmark/commit/9f1f5fe71b444ef92b3e2229ec6141eee58ccf97))
* **readme:** use the homepage example ([79633ce](https://github.com/8gears/svgmark/commit/79633ce56735dfa734b1ced238a6d11700d3c718))
* **site:** add the SVGMARK block-letter logo ([81b199b](https://github.com/8gears/svgmark/commit/81b199beded45626fcfdde5b712a7ad36331022f))
* **site:** build the site with Hugo for Cloudflare Pages ([8e337ec](https://github.com/8gears/svgmark/commit/8e337ec6e1d85f516f76328ae9780d7a19b62d9c))
* **site:** show the svgmark flow as the hero, hand-drawn ([fd936bd](https://github.com/8gears/svgmark/commit/fd936bd46220f6fac9f3bd50436c50355f36deea))
* **skill:** add Venn, heatmap, radar and line chart patterns ([ffc4faf](https://github.com/8gears/svgmark/commit/ffc4faf4b38a7ed76388a701035ca15d724ff9a1))

## 0.7.2
- update to sauron 0.60
- fix: [issue#89](https://github.com/ivanceras/svgbob/issues/89)
- fix: due to changes in sauron jss
- local develop branch usually uses local dep version
- Merge pull request #99 from deining/bump-workflow-actions
- Merge pull request #101 from Neo-J-A/master
- use the latest published sauron crate
- update axum in svgbob server
- refactor: organize `circle_map`, show the map at the top most
- chore: replace `lazy_static` with once_cell::Lazy
- update dep `itertools` and `indexmap`
- chore: update `nalgebra` 0.30 -> 0.32, `parry2d` 0.8 -> 0.13
- chore: use the published sauron 0.57.0 version
- ix: update to newest version of sauron
- fix: follow the rust conventions for svg tags and attributes
- update to new version of sauron
- fix imports due to changes in newest sauron
- feat: Added `stroke_color` option to CLI

## 0.7.1
- Fix: the legend css should also be under `.svgbob` namespace for it to take effect
- Fix: the overly thick marker width of big_open circle letter `O` with stroke-width:1 instead of 2.

## 0.7.0
- feat: **Breaking** make all the styles be contained under a .svgbob class, in order to prevent the other svg elements from clashing with other svg elements in the document outside of svgbob svg
   - Fixes [Issue #100](https://github.com/ivanceras/svgbob/issues/100)
- feat: remove multiple Polygon tag for arrow characters
- refactor: remove is_shared_x and is_shared_y since it is not used
- refactor: change the names of the circle according to their index instead of their diameter
- feat: implement THREE_QUARTERS_ARC circles, you can now draw circles 3/4 through
   ![svgbob-circles](https://user-images.githubusercontent.com/7972655/232184480-b20bc2c3-10f7-4467-8598-ef497122e3c9.png)
- feat: remove merge_line_with_polygon as it is buggy as well
- feat: improve endorse function to use re_endorse
- feat: use the old algorithmn for adding multiple fragments, remove buggy code for merging line and marker_line
- refactor: give a name to the cells in the half arc first
- disable merge_marker_line since it is buggy
- refactor: use index_map for the Circle span to preserve the order of the circles being inserted
- feat: fix and improve spans for HALF_ARC_SPAN
- fix: localize points to bottom_half and right_half of HALF_ARCS
- improvement on the HALF ARC span, extracted from the circle_art instead of assembling it from the QUARTER_ARCS
- refactor: use correct names of variables
- fix: remove panicking in the fragment_span merge
- refactor: convert group_recursive into using Merge trait
- convert into_<..> methods to impl From
- refactor: improve second_pass_merge
- breaking: remove settings from the low-level function calls
- refactor: improve the code by unifying the algorithmn of merging objects using the Merge trait
- feat: add a trait Merge to unify common algorithmns for merging fragments
- feat: add re_endorse function for retrying re-endorsing the rest of the fragments into possible shapes
- feat: add dynamic behavior for asterisk with horizontal dashes
- feat: add a new function which returns regular fragments and touching fragments
- feat: use FragmentSpan for most fragments
- refactor: move the functions to their modules
- feat: make fragment buffer contains the original char
- feat: add a function to test bounding cells for contacts
- feat: add FragmentSpan
- feat: add a method to check if a cell hits a span
- feat: rename intersects_bounds to is_bounded and checking must be all cells are inside the bounds specified
- feature: add intersect_bounds method for Span

## 0.6.7
- bump dep sauron to 0.50.5

## 0.6.6
- bump dep sauron to 0.45.0

## 0.6.5
- added svgbob_server package for serving svgbob in a rest api call
- bump dep sauron to 0.44.0

## 0.6.4

- simplify circle art
- improve the implementation of quarter arc making them consistent and work correctly.

## 0.6.3
- move Settings to the top level of this crate

## 0.6.2
- Reorganize directory structure, update to sauron 0.43.4
- reexport nalgebra, add logging on points ord

## 0.6.1
- Improve code readability on view by using arrays instead of vec
- Modify the algorithm for endorse such that circles and arcs are matched by their ascii art rather than their computed fragments, this way, it can intersect with other fragments

## 0.6.0
- Update to sauron 0.41.0
- Fix jss
## 0.5.5
- issue#38
- Add test for issue#38 and remove panicking code due to char boundary error

## 0.5.4
- Update sauron version to `0.40`
- Use `sauron::jss` macro to simplify creating a css from settings
- Add a compressed variant to the generated svg
- Add a little arrowed arc in unicode map
- Use the `parry2d` as a new new of the old library `ncollide2d`

# 0.5.3
- Update to the lastest version of `nalgebra` and `ncollide2d`.
- Add a public function for Rect fragment to determine whether it is using a rounded rectangle or not

# 0.5.2
- overhaul circle map algorithm calculating centers and radius based on the circle art(number of cells occupied horizontally), specified edge_case, and offset from top cell to the circle_radius

# 0.5.1
- Improve implementation of is_intersecting
- Include circle in intersection test
- Add a function to return regular shapes such as circle and rect, this will be used for testing hit, which fragment is hit
- Initial implementation for testing hit/intersection AABB to any fragment
- refactor group_node_and_fragments to clearly group the fragments first, as this will be used to test for fragment hit test

# 0.5.0
- All the changes in 0.5.0-alpha.* is now on this version.

## 0.5.0-alpha.12
- Adds a parameter in the Settings to specify whether or not Arrow heads will merge with lines. The default value is false, hence the arrow heads will be rendered as polygons instead of a marker to a line
    - Improve polygons for arrow, open circles, filled_circles, squares and diamonds
    - Pass the settings to merge functions, so the user can opt to chose whether or not to allow mergin_line_with_shapes
- Add DIAMETER_CIRCLE lookup and addition circle art.
- Add a function to convert ascii to svg with an override size
- Add default implementation for StringBuffer

## 0.5.0-alpha.11
- Reinstated double quote escaping of text that are not meant to be interpreted as drawing element
- Fix merging of polygons and lines, arrows and lines, circles and lines.
- Disabled merging of marker_line to any other shape for now.

## 0.5.0-alpha.4
- update to sauron `0.24.0`

## 0.5.0-alpha.3
- remove local paths
- update to sauron `0.23.0`

## 0.5.0-alpha.2
-  re-export `sauron::Node`

## 0.5.0-alpha.1
- Expose the with-dom feature in svgbob, this is to allow usage of the generated node readily usable as is in sauron projects, provided they uses the same version of sauron library
- Make functions that return Node<()> into a return generics Node<MSG> to allow usage of Node<MSG> generics in sauron apps
- Fix the behaviour of merging line and polygon tags, the direction of the arrow is now correct and only dealing with line that is in the same direction of the arrow marker
- Merging line with arrow and heading with opposite direction is not yet dealth

## 0.5.0-alpha.0
- rewrite core architecture to support shape tagging and styling
