# Function identification

Unported functions with placeholder names that run with every port on. Built by
`openzt/scripts/unnamed_functions.py`; names, categories and evidence are filled in by hand.
Categories: simulation logic, loading, interface, drawing, sound, library or compiler code, stub.
Confidence: confirmed, likely, unknown.

- Port-side records read: 49. Placeholder names in the call graph that run: 392.
- Removed: 0 ported, 39 named since the export, 0 no longer a function.
- Targets: 353 (114 during ticks and actions).

## Totals

The 353 targets, after Stage 9. None is left with a placeholder name: the script, run on the live names, reports 0
targets.

| Category | Confirmed | Likely | Unknown | Of which during ticks and actions |
| --- | --- | --- | --- | --- |
| Simulation logic | 11 | 0 | 0 | 9 |
| Loading | 67 | 0 | 0 | 2 |
| Interface | 94 | 0 | 0 | 46 |
| Drawing | 20 | 0 | 0 | 3 |
| Sound | 10 | 0 | 0 | 6 |
| Library or compiler code | 151 | 0 | 0 | 48 |
| Stub | 0 | 0 | 0 | 0 |
| Total | 353 | 0 | 0 | 114 |

The ten functions under "Stage 9" are not targets and are not counted here.

## Stage 2: Ticks and actions, part 1

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x00402385` | `FUN_00402385` | 28 | `msvc_std::basic_string<>::scalar_deleting_destructor_0x402385` | library or compiler code | confirmed | Frees a three-pointer buffer, deletes `this` on flag bit 0; callers loop it over 12-byte string elements. |
| `0x004074a1` | `FUN_004074a1` | 3 | `OOAnalyzer::DX8Sound::isPlaying_tail_0x4074a1` | sound | confirmed | Split-off return-false exit of `DX8Sound::isPlaying` after its GetStatus error log; only entered from it. |
| `0x00415f2e` | `FUN_00415f2e` | 134 | `msvc_crt::ceil` | library or compiler code | confirmed | CRT shape: control word `0x1b3f` (round up), exception opcode 12; macOS `getHabitatRating` calls `ceil`. |
| `0x00416cea` | `OOAnalyzer::cls_0x445080::meth_0x4bb830` | 32 | `OOAnalyzer::GXCanvas::isColorKey` | drawing | confirmed | Reads the surface colour key, compares it with `getPixel`; macOS `UIControl::hitTest` calls `GXCanvas::isColorKey` here. |
| `0x00418cfd` | `FUN_00418cfd` | 21 | `BFText::lengthInCharacters_tail_0x418cfd` | library or compiler code | confirmed | Split-off character-counting loop of `BFText::lengthInCharacters` (DBCS lead-byte table). |
| `0x0041a2fb` | `FUN_0041a2fb` | 20 | `ZTUI::multianimal::update` | interface | confirmed | Same slot in `ZTUI::update` and same body as macOS: 10 s refresh calling `refillAnimalDisplay`. |
| `0x0041a34c` | `FUN_0041a34c` | 51 | `ZTUI::cbuildinginfo::update` | interface | confirmed | Matches macOS: force flag, 5 s throttle, verify selected entity is a building, `updateInfo`, clear flag. |
| `0x0041a367` | `FUN_0041a367` | 36 | `ZTUI::ncbuildinginfo::update` | interface | confirmed | Matches macOS: 5 s throttle with no force flag, verify selected building, `updateInfo`. |
| `0x0041a3ba` | `FUN_0041a3ba` | 21 | `ZTUI::rescon::update` | interface | confirmed | Same slot in `ZTUI::update` as macOS: force flag, settable interval, `updateInfo`. |
| `0x0041a3f3` | `FUN_0041a3f3` | 35 | `ZTUI::heliinfo::update` | interface | confirmed | Matches macOS: force flag, 1 s throttle, selected building, `updateInfo`. |
| `0x0041a413` | `FUN_0041a413` | 38 | `ZTUI::filterinfo::update` | interface | confirmed | Matches macOS: force flag, 1 s throttle, `ZTTankFilter` cast, `updateInfo` else hide. |
| `0x0041c5a4` | `OOAnalyzer::cls_0x4cb160::meth_0x4cb160` | 218 | `OOAnalyzer::DX8Sound::instantiate_inner` | sound | confirmed | Body matches macOS `DX8Sound::instantiate` (create buffer, lock, copy, unlock); `0x41c77c` only forwards to it. |
| `0x0041c7ea` | `OOAnalyzer::cls_0x41c7ea::meth_0x41c7ea` | 168 | `msvc_std::tree28::_Insert_0x41c7ea` | library or compiler code | confirmed | Red-black tree node insert and rebalance, 28-byte nodes. |
| `0x0041c89a` | `OOAnalyzer::cls_0x41c89a::meth_0x41c89a` | 98 | `msvc_std::tree28::insert_unique_0x41c89a` | library or compiler code | confirmed | Unique-key descent that calls the 28-byte node insert; used by `DX8SndMgr::addToPlaying`. |
| `0x0041e5fb` | `FUN_0041e5fb` | 3 | `BFResourcePtr::reset_0x41e5fb` | loading | confirmed | Assigns null through `0x41e604`; same shape as `BFResourcePtr::reset_0x4ab9e3`. Destroys `SNDSoundResource`'s handle. |
| `0x0041e604` | `OOAnalyzer::cls_0x41e604::meth_0x41e604` | 20 | `BFResourcePtr::assign_0x41e604` | loading | confirmed | Same body as `BFResourcePtr::assign_0x4ab9ec`: `delref` old, store, add a reference. |
| `0x0041e63b` | `FUN_0041e63b` | 2 | `OOAnalyzer::SNDSoundResource::~SNDSoundResource_tail_0x41e63b` | sound | confirmed | Split-off epilogue of `SNDSoundResource::~SNDSoundResource`. |
| `0x0041e654` | `OOAnalyzer::AI_cls_0x404fd6::meth_0x41e654` | 23 | `msvc_std::tree28::erase_0x41e654` | library or compiler code | confirmed | Rebalance-for-erase, frees to the 25-32 byte freelist, decrements size; used by `DX8SndMgr::removeFromPlaying`. |
| `0x0041e68e` | `FUN_0041e68e` | 6 | `msvc_std::tree28::erase_wrapper_0x41e68e` | library or compiler code | confirmed | Copies its iterator argument and calls the erase at `0x41e654`. |
| `0x00429b8c` | `FUN_00429b8c` | 59 | `msvc_std::linear_insert_0x429b8c` | library or compiler code | confirmed | STL linear insert with a comparator, called from the insertion and stable sort helpers. |
| `0x004407ff` | `FUN_004407ff` | 72 | `OOAnalyzer::DX8Sound::play_tail_0x4407ff` | sound | confirmed | Split-off volume, pan and play tail of `DX8Sound::play`. |
| `0x00441834` | `FUN_00441834` | 72 | `OOAnalyzer::DX8Sound::playLooped_tail_0x441834` | sound | confirmed | Split-off volume, pan and looped-play tail of `DX8Sound::playLooped`. |
| `0x0044283e` | `FUN_0044283e` | 24 | `OOAnalyzer::UIControl::hitTest_tail_0x44283e` | interface | confirmed | Split-off exit of `UIControl::hitTest` (parent fallback). |
| `0x0044310d` | `FUN_0044310d` | 5 | `BFText::__as_tail_0x44310d` | library or compiler code | confirmed | Split-off epilogue of `BFText::__as`. |
| `0x004436f6` | `OOAnalyzer::cls_0x41acf5::meth_0x4436f6` | 98 | `OOAnalyzer::BFUIMgr::playSound` | sound | confirmed | Callers pass `GLOBAL_BFUIMgr`; finds an id in a map and plays the sound, as macOS `BFUIMgr::playSound`. |
| `0x00443c33` | `OOAnalyzer::ZTMapView::meth_0x443c33` | 22 | `OOAnalyzer::ZTMapView::getTempEntity` | interface | confirmed | Same body as macOS `ZTMapView::getTempEntity`: first temp-list item's entity, null when empty. |
| `0x00471055` | `OOAnalyzer::BFTile::meth_0x471055` | 22 | `msvc_std::list<uint>::insert_range_wrapper_0x471055` | library or compiler code | confirmed | Same code shape as `msvc_std::list<uint>::insert_range_wrapper_0x40efe3`. |
| `0x0047158c` | `FUN_0047158c` | 48 | `ZTUI::multistaff::setSelection` | interface | confirmed | Matches macOS `multistaff::setSelection`: index of the entity in the multistaff list, set on the list box. |
| `0x00471831` | `FUN_00471831` | 53 | `ZTUI::staffinfo::hideMaintControls` | interface | confirmed | Windows only. Hides elements `0xded`, `0x25a`; the staff panel callback calls it for non-maintenance staff. |
| `0x004718c7` | `FUN_004718c7` | 80 | `ZTUI::staffinfo::showNonMaintControls` | interface | confirmed | Windows only. Shows elements `0xdfa`, `0xdec`, `0x259`; same caller, non-maintenance branch. |
| `0x00472243` | `FUN_00472243` | 80 | `ZTUI::staffinfo::hideNonMaintControls` | interface | confirmed | Windows only. Hides elements `0xdfa`, `0xdec`, `0x259`; same caller, `ZTMaint` branch. |
| `0x00472348` | `FUN_00472348` | 53 | `ZTUI::staffinfo::showMaintControls` | interface | confirmed | Windows only. Shows elements `0xded`, `0x25a`; same caller, `ZTMaint` branch. |
| `0x004741de` | `FUN_004741de` | 5 | `ZTUI::cbuildinginfo::forceUpdate` | interface | confirmed | Matches macOS: sets the force flag and calls `cbuildinginfo::update(0)`. |

## Stage 3: Ticks and actions, part 2

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x00474bd9` | `FUN_00474bd9` | 22 | `msvc_std::tree24::_Erase_0x474bd9` | library or compiler code | confirmed | Recursive subtree erase freeing to the 17-24 byte freelist; `recalcShowStats` fills the same map with `tree24::insert_hint_0x5ab9f5`. |
| `0x00474d1f` | `FUN_00474d1f` | 166 | `OOAnalyzer::ZTShowInfo::getMonthsOperating` | simulation logic | confirmed | Matches macOS `ZTShowInfo::getMonthsOperating`: date now minus the date in the map entry for `+0xc`, in days, over 30, at least 1. |
| `0x00474e27` | `FUN_00474e27` | 23 | `msvc_std::tree20::_Erase_0x474e27` | library or compiler code | confirmed | Recursive subtree erase of the species list built in `addSpeciesFromHabitat`, whose nodes are freed as 20 bytes. |
| `0x00474e4a` | `FUN_00474e4a` | 10 | `OOAnalyzer::ZTShowInfo::getAverageReceipts` | simulation logic | confirmed | Windows only (inlined into macOS `updateStats`). Total receipts `+0x9c` over `getMonthsOperating`; element `0x2b8a`. |
| `0x00474e76` | `FUN_00474e76` | 9 | `OOAnalyzer::ZTShowInfo::getAverageAttendance` | simulation logic | confirmed | Windows only (inlined into macOS `updateStats`). Total attendance `+0x84` over `getMonthsOperating`; element `0x2b86`. |
| `0x00474ea0` | `FUN_00474ea0` | 9 | `OOAnalyzer::ZTShowInfo::getAverageUpkeep` | simulation logic | confirmed | Windows only (inlined into macOS `updateStats`). Total upkeep `+0x90` over `getMonthsOperating`; element `0x2b8e`. |
| `0x0047cd04` | `OOAnalyzer::cls_0x61951e::meth_0x47cd04` | 20 | `msvc_std::vector_vec16::release_buffer_0x47cd04` | library or compiler code | confirmed | Frees a buffer sized in 16-byte elements (freelist or `operator delete`); called by `vector_vec16::resize_0x58e5b1`. |
| `0x0047f895` | `msvc_std::tree::meth_0x47f895` | 65 | `msvc_std::tree20::erase_range_0x47f895` | library or compiler code | confirmed | Tree `erase(first, last)`: whole-tree clear fast path, else per-node `tree20::erase`. |
| `0x0047f919` | `msvc_std::tree::meth_0x47f919` | 117 | `msvc_std::tree20::erase_key_0x47f919` | library or compiler code | confirmed | Tree `erase(key)`: finds both bounds, counts the range, erases it, returns the count. |
| `0x00489303` | `FUN_00489303` | 159 | `OOAnalyzer::BFMap::validateSelection_tail_0x489303` | simulation logic | confirmed | Split-off vector growth copy inside `BFMap::validateSelection`; entered only from that function's own code. |
| `0x0048d0c3` | `FUN_0048d0c3` | 43 | `OOAnalyzer::ZTMapView::setSelectedEntity_tail_0x48d0c3` | interface | confirmed | Split-off branch of `ZTMapView::setSelectedEntity` (hide the info plaque, then store the new selection). |
| `0x0048f0fc` | `switchD_0048e8e5::caseD_0` | 275 | `OOAnalyzer::ZTMapView::doSnake_tail_0x48f0fc` | interface | confirmed | Split-off switch case of `ZTMapView::doSnake` (calls `doXSnake`, `doYSnake`, `setCurrentCost`). |
| `0x0049304a` | `msvc_std::tree::meth_0x49304a` | 23 | `msvc_std::tree20::_Erase_0x49304a` | library or compiler code | confirmed | Recursive subtree erase; `unhiliteHabitats` frees the same set's nodes as 20 bytes. |
| `0x0049c2cc` | `msvc_std::deque::meth_0x49c2cc` | 28 | `msvc_std::deque<UIMessage>::pop_back_0x49c2cc` | library or compiler code | confirmed | Deque `pop_back` across a block boundary with 32-byte `UIMessage` elements; called by `UIMessageQueue::addMessage` when full. |
| `0x004a0932` | `FUN_004a0932` | 37 | `ZTUI::habitatinfo::removeSelection` | interface | confirmed | Matches macOS `habitatinfo::removeSelection`: find the animal in the panel list, erase it, `removeString` on the list box. |
| `0x004b0eb1` | `FUN_004b0eb1` | 104 | `msvc_crt::__add_12` | library or compiler code | confirmed | CRT `___add_12`: 96-bit add with carry. |
| `0x004b0f63` | `FUN_004b0f63` | 54 | `msvc_crt::__multtenpow12` | library or compiler code | confirmed | CRT `___multtenpow12`: multiplies by entries of the positive or negative powers-of-ten tables. |
| `0x004b1055` | `FUN_004b1055` | 44 | `msvc_crt::__ld12mul` | library or compiler code | confirmed | CRT `___ld12mul`: 12-byte long double multiply. |
| `0x004b1251` | `FUN_004b1251` | 341 | `msvc_crt::I10_OUTPUT` | library or compiler code | confirmed | CRT `$I10_OUTPUT`: long double to decimal digits, with the `1#INF`, `1#QNAN` strings. |
| `0x004b159a` | `FUN_004b159a` | 34 | `msvc_crt::_fltout` | library or compiler code | confirmed | CRT `_fltout`: `__dtold` then `$I10_OUTPUT` into a static result structure. |
| `0x004b15fe` | `FUN_004b15fe` | 94 | `msvc_crt::_cftof2` | library or compiler code | confirmed | CRT `_cftof2`: `%f` layout; called by `__cfltcvt`. |
| `0x004b1683` | `FUN_004b1683` | 70 | `msvc_crt::__dtold` | library or compiler code | confirmed | CRT `__dtold`: double to 80-bit long double. |
| `0x004b171d` | `FUN_004b171d` | 34 | `msvc_crt::_fptostr` | library or compiler code | confirmed | CRT `_fptostr`: copies digits with decimal rounding. |
| `0x004b1789` | `FUN_004b1789` | 18 | `msvc_crt::_shift` | library or compiler code | confirmed | CRT `_shift`: `memmove` of a string up by n characters. |
| `0x004b1879` | `FUN_004b1879` | 24 | `msvc_crt::_fptostr_tail_0x4b1879` | library or compiler code | confirmed | Split-off round-up tail of `_fptostr`. |
| `0x004b1dab` | `OOAnalyzer::ZTScenarioTimer::meth_0x4b1dab` | 198 | `msvc_std::vector<GXMixerLink>::operator_assign_0x4b1dab` | library or compiler code | confirmed | Vector assignment with 12-byte elements copied and destroyed as `GXMixerLink`. |
| `0x004b2afd` | `FUN_004b2afd` | 9 | `ZTUI::guestinfo::hide` | interface | confirmed | Hides element 9. Same position in `ZTUI::init` as macOS `guestinfo::init` (same body) and the guest branch of deselect. |
| `0x004d7a53` | `OOAnalyzer::cls_0x4d7a53::meth_0x4d7a53` | 62 | `msvc_std::list<uint>::merge_0x4d7a53` | library or compiler code | confirmed | `list::merge` with a predicate, by node splicing; used by the two list sorts. |
| `0x004d7ae3` | `OOAnalyzer::cls_0x4d7ae3::meth_0x4d7ae3` | 52 | `msvc_std::list<uint>::default_ctor_0x4d7ae3` | library or compiler code | confirmed | Empty-list constructor (16-byte bucket), passed as the element constructor of the 64-list sort scratch array. |
| `0x004d7b3c` | `virt_meth_0x503e40` | 123 | `OOAnalyzer::BFUIMgr::sort` | interface | confirmed | Matches macOS `BFUIMgr::sort`: sort the list at `+0x30`, then call the sort slot on every element with the same predicate. |
| `0x004da045` | `FUN_004da045` | 14 | `ZTUI::main::setBulldozerEnabled` | interface | confirmed | Matches macOS `main::setBulldozerEnabled`: enable or disable element `0x404`; called from terraform activate and exit. |
| `0x004da07d` | `FUN_004da07d` | 20 | `OOAnalyzer::ZTMapView::setMapGrid` | drawing | confirmed | Matches macOS `ZTMapView::setMapGrid`: compare with the current grid flag, set it; called at that point of `exit_override`. |
| `0x004dfae5` | `FUN_004dfae5` | 35 | `OOAnalyzer::ZTMapView::isObjectSurfacePlacement` | simulation logic | confirmed | Matches macOS `ZTMapView::isObjectSurfacePlacement`: scenery type byte, else a unit type virtual, else false. |
| `0x004e04ee` | `OOAnalyzer::cls_0x4e04ee::meth_0x4e04ee` | 58 | `OOAnalyzer::BFTile::hasSharedEntity` | simulation logic | confirmed | Matches macOS `BFTile::hasSharedEntity` (2x2 by 2x2 pointer comparison); used by `checkFencePlacement`. |
| `0x004e0958` | `OOAnalyzer::cls_0x4e0958::meth_0x4e0958` | 31 | `msvc_std::vector_t_152::release_buffer_0x4e0958` | library or compiler code | confirmed | Frees a buffer sized in 152-byte elements; used by the `UIControl` and `ZTAdvTerrainMgr` destructors. |
| `0x004e0b5a` | `FUN_004e0b5a` | 34 | `msvc_std::list24::list24_dtor_0x4e0b5a` | library or compiler code | confirmed | Destroys the `list24` member `UIControl` builds with `list24_ctor`: free each node's buffer, then the head. |
| `0x004e0d9a` | `OOAnalyzer::cls_0x4e0d9a::meth_0x4e0d9a` | 55 | `OOAnalyzer::UIRadioSet::removeButton` | interface | confirmed | Matches macOS `UIRadioSet::removeButton`: clear the button's set pointer, remove it, clear the selected button. |
| `0x004e664a` | `FUN_004e664a` | 41 | `ZTUI::hirestaff::hideInfo` | interface | confirmed | Matches macOS hire staff `hideInfo`: empties the text of two elements (`0xe1b`, `0xe1d`). |
| `0x004e66bf` | `FUN_004e66bf` | 25 | `ZTUI::hirestaff::hideInfoLabels` | interface | confirmed | Matches macOS hire staff `hideInfoLabels`: hides three elements. |
| `0x004e6711` | `FUN_004e6711` | 14 | `unclickHireStaffList` | interface | confirmed | Matches macOS `unclickHireStaffList`: `hideInfo`, `hideInfoLabels`, `hideRotateButtons`, clear the temp entity. |
| `0x004e68bf` | `FUN_004e68bf` | 6 | `OOAnalyzer::ZTMapView::setEntityPosition_tail_0x4e68bf` | interface | confirmed | Split-off flag-clearing exit of `ZTMapView::setEntityPosition`. |
| `0x004e6a92` | `FUN_004e6a92` | 23 | `ZTUI::hirestaff::setCost` | interface | confirmed | Matches macOS hire staff `setCost`: `setMoneyText(0xe1b, cost)`; called by `showInfo`. |
| `0x004e6ef3` | `FUN_004e6ef3` | 233 | `ZTUI::hirestaff::sortList` | interface | confirmed | Matches macOS `sortList`: `std::sort` of the hire staff type vector with `staffCompare`; called by `repopulateObjList`. |
| `0x004e6fd6` | `FUN_004e6fd6` | 66 | `staffCompare` | interface | confirmed | Matches macOS `staffCompare`: same keeper, maint and guide type tests. |
| `0x004e9311` | `OOAnalyzer::cls_0x406db6::meth_0x4e9311` | 30 | `msvc_std::list24::erase_range_0x4e9311` | library or compiler code | confirmed | Erases a range of the `list24` member; the tail of a list assignment in the `UIControl` copy constructor. |

## Stage 4: Ticks and actions, part 3

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x004e9332` | `OOAnalyzer::UIImageSet::meth_0x4e9332` | 250 | `OOAnalyzer::UIControl::setIcon` | interface | confirmed | `GXMixer const&` overload: matches macOS `UIControl::setIcon` (release surface, `clearAll` on an empty set, copy the mixer, `setIconParms`); the copy constructor calls it at the macOS position. |
| `0x004e9408` | `OOAnalyzer::cls_0x4e9408::cls_0x4e9408` | 309 | `msvc_std::deque<GXMixerChain>::operator_assign_0x4e9408` | library or compiler code | confirmed | Deque assignment (erase the surplus or copy and append); macOS `UIControl` copy constructor assigns a `deque<GXMixerChain>` there. |
| `0x004e9a10` | `OOAnalyzer::UIElement::cls_0x63203c` | 147 | `OOAnalyzer::UIElement::UIElement` | interface | confirmed | `UIElement` copy constructor, an overload of `0x50f8e7`: macOS `UIControl` copy constructor calls `UIElement::UIElement` first. |
| `0x004e9c4f` | `OOAnalyzer::cls_0x4e9408::meth_0x4e9c4f` | 309 | `msvc_std::deque<GXMixerChain>::erase_range_0x4e9c4f` | library or compiler code | confirmed | Deque `erase(first, last)`: moves the shorter side, destroys `vector<GXMixerLink>` elements, frees blocks, returns an iterator. |
| `0x004e9cde` | `FUN_004e9cde` | 34 | `OOAnalyzer::UIRadioSet::addButton` | interface | confirmed | Matches macOS `UIRadioSet::addButton`: insert in the button list and set the button's set pointer (the field `removeButton` clears). |
| `0x004e9d37` | `FUN_004e9d37` | 78 | `msvc_std::deque<GXMixerChain>::copy_0x4e9d37` | library or compiler code | confirmed | Copies a deque iterator range into another, assigning `vector<GXMixerLink>` elements across block boundaries. |
| `0x004e9dbd` | `FUN_004e9dbd` | 62 | `msvc_std::deque<GXMixerChain>::copy_wrapper_0x4e9dbd` | library or compiler code | confirmed | Calls `copy_0x4e9d37` and returns the resulting iterator. |
| `0x004e9fea` | `FUN_004e9fea` | 27 | `OOAnalyzer::UIScrollingRegion::setSelection` | interface | confirmed | Matches macOS `UIScrollingRegion::setSelection`: find the button by id, show it, `UIRadioSet::selectButton`; called by `repopulateObjList`. |
| `0x004ea04f` | `FUN_004ea04f` | 146 | `ZTUI::general::convertAndEditEntityTypeVector` | interface | confirmed | Matches macOS: keep the types that are flagged and pass `entityTypeIsDisplayed`, free the by-value input vector. |
| `0x004ede8c` | `FUN_004ede8c` | 142 | `OOAnalyzer::BFEntity::setDrawSelectionGraphic` | drawing | confirmed | Matches macOS `BFEntity::setDrawSelectionGraphic`: flag, tick count or -1 for a unit, `totalClear` the mixer chosen by footprint size. |
| `0x004ee4c9` | `FUN_004ee4c9` | 62 | `ZTUI::multianimal::setSelection` | interface | confirmed | Matches macOS `multianimal::setSelection` (index in a tree, list box set selected); follows `animalinfo` show and hide in `setSelectedEntity`. Not `animalinfo::setAnimal`. |
| `0x004ee5a3` | `FUN_004ee5a3` | 9 | `ZTUI::animalinfo::hide` | interface | confirmed | Hides element 6, which `animalinfo::show` shows; macOS calls it in the animal deselect branch. |
| `0x004ee7fe` | `FUN_004ee7fe` | 64 | `ZTUI::habitatinfo::setSelection` | interface | confirmed | Matches macOS `habitatinfo::setSelection(ZTAnimal*)`: set the habitat, select the animal in the list box; called by `showAnimalInfo`. |
| `0x004f8b35` | `FUN_004f8b35` | 92 | `OOAnalyzer::UBEntry::UBEntry` | simulation logic | confirmed | Undo entry constructor taking a string by value; macOS `ZTUndoBuffer::addAction` builds a `UBEntry` here. |
| `0x004f8c1a` | `FUN_004f8c1a` | 71 | `msvc_std::list<UBEntry>::insert_0x4f8c1a` | library or compiler code | confirmed | List node insert copying a `UBEntry` and its string; the insert after the constructor in `addAction`. |
| `0x004f9729` | `FUN_004f9729` | 23 | `ZTUI::general::arePlaquesShown` | interface | confirmed | Matches macOS `arePlaquesShown` (two elements visible); precedes `hidePlaques` in `cancelCurrentOperation`. |
| `0x004fb08c` | `FUN_004fb08c` | 14 | `OOAnalyzer::ZTEcon::canAfford` | simulation logic | confirmed | Matches macOS `ZTEcon::canAfford`: true unless the cost is positive and above the cash; called by `fillTank` and `cancelTerraform`. |
| `0x004fb8fe` | `FUN_004fb8fe` | 30 | `OOAnalyzer::ZTTankHeightMode::getMousePos` | interface | confirmed | Matches macOS `ZTTankHeightMode::getMousePos`: cursor position to client coordinates, third word zero. |
| `0x004ff7dc` | `switchD_004ff7d5::caseD_0` | 419 | `OOAnalyzer::BFUIMgr::confirmDialog_tail_0x4ff7dc` | interface | confirmed | Split-off switch cases and modal message loop of `BFUIMgr::confirmDialog`; entered only from it. |
| `0x00508bcc` | `OOAnalyzer::AI_cls_0x404fd6::meth_0x508bcc` | 33 | `msvc_std::set<ptr>::clear_0x508bcc` | library or compiler code | confirmed | Tree clear of the set that `selectTankMergeFence` then fills with `set<ptr>::insert_0x5b355e`. |
| `0x0050abcc` | `FUN_0050abcc` | 56 | `msvc_std::find_pair_0x50abcc` | library or compiler code | confirmed | Linear search of a list for a two-word value; used by `confirmMergeHabitats` on the merged habitat pairs. |
| `0x0050ac50` | `FUN_0050ac50` | 29 | `msvc_std::list16::insert_0x50ac50` | library or compiler code | confirmed | List insert of a 16-byte node holding a two-word value; same caller. |
| `0x0050b74c` | `OOAnalyzer::AI_cls_0x404fd6::meth_0x50b74c` | 23 | `msvc_std::set<ptr>::_Erase_0x50b74c` | library or compiler code | confirmed | Recursive subtree erase used by `clear_0x508bcc` and the bulldozer mode destructor. |
| `0x00589498` | `switchD_0041ce69::caseD_31` | 196 | `OOAnalyzer::BFApp::buildString_tail_0x589498` | interface | confirmed | Split-off format-specifier switch cases of `BFApp::buildString`, reached from its jump table. |
| `0x0058b750` | `FUN_0058b750` | 9 | `ZTUI::staffinfo::hide` | interface | confirmed | Hides element `0x11`, which `staffinfo::show` shows; staff deselect branch. `ZTUI::init` calls it where macOS calls the identical `staffinfo::init`. |
| `0x00592cd9` | `FUN_00592cd9` | 29 | `msvc_std::uninitialized_copy16_0x592cd9` | library or compiler code | confirmed | Uninitialized copy of 16-byte elements; used by the vector-of-vectors resize and insert. |
| `0x0059c8e3` | `FUN_0059c8e3` | 151 | `ZTUI::general::countPanelsShown` | interface | confirmed | Matches macOS `countPanelsShown`: selected entity plus each visible panel; `cancelCurrentOperation` hides all layouts when positive. |
| `0x0059f659` | `OOAnalyzer::BFTile::meth_0x59f659` | 17 | `msvc_std::tree24::lower_bound_0x59f659` | library or compiler code | confirmed | Lower bound by 16-bit key on the 24-byte-node map `recalcShowStats` fills with `tree24::insert_hint_0x5ab9f5`. |
| `0x0059f7db` | `OOAnalyzer::BFTile::meth_0x59f7db` | 37 | `msvc_std::list<uint>::copy_ctor_0x59f7db` | library or compiler code | confirmed | Allocates a 12-byte head node and inserts the source list's range. |
| `0x005b0199` | `FUN_005b0199` | 48 | `ZTUI::multiguest::setSelection` | interface | confirmed | Matches macOS `multiguest::setSelection` (index in a list, list box set selected); follows `guestinfo` show and hide. Not `guestinfo::setGuest`. |
| `0x005e60ce` | `FUN_005e60ce` | 14 | `OOAnalyzer::ZTAssignHabitatMode::checkMouseOverEntity_tail_0x5e60ce` | interface | confirmed | Split-off branch of `ZTAssignHabitatMode::checkMouseOverEntity`; jumps back to its epilogue. |
| `0x0061951e` | `OOAnalyzer::cls_0x61951e::cls_0x61951e` | 151 | `msvc_std::vector_rec16::ctor_capacity_0x61951e` | library or compiler code | confirmed | Allocates an empty vector with room for n 16-byte elements. |
| `0x00619b79` | `FUN_00619b79` | 13 | `msvc_std::_Construct16_0x619b79` | library or compiler code | confirmed | Null-checked copy construction of one 16-byte element. |
| `0x00619e62` | `FUN_00619e62` | 89 | `msvc_std::vector_vec16::uninitialized_fill_n_0x619e62` | library or compiler code | confirmed | Copy-constructs n vectors of 16-byte elements; called by `vector_vec16::resize_0x58e5b1`. |
| `0x00622bb3` | `OOAnalyzer::UIMessageQueue::meth_0x622bb3` | 83 | `OOAnalyzer::UIListBox::moveSelectionUp` | interface | confirmed | Matches macOS `UIListBox::moveSelectionUp`; called by `moveTrickUp`. |
| `0x00622cad` | `OOAnalyzer::UIMessageQueue::meth_0x622cad` | 93 | `OOAnalyzer::UIListBox::moveSelectionDown` | interface | confirmed | Matches macOS `UIListBox::moveSelectionDown`; called by `moveTrickDown`. |

## Stage 5: Boot and load, part 1

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x0040778e` | `FUN_0040778e` | 50 | `inflate_blocks_reset` | library or compiler code | confirmed | zlib 1.1.3. Same body as macOS `inflate_blocks_reset`: save the check value, free by mode, reset window pointers. |
| `0x004077ec` | `FUN_004077ec` | 28 | `inflateReset` | library or compiler code | confirmed | zlib 1.1.3. `inflateReset`: clear totals and message, set the mode, call `inflate_blocks_reset`. |
| `0x0040785e` | `OOAnalyzer::cls_0x40785e::meth_0x40785e` | 63 | `ZLibBuffer::allocate` | loading | confirmed | Same body as macOS `ZLibBuffer::allocate`: walk or extend the chain past in-use buffers, grow to a power of two, mark in use. |
| `0x00407898` | `FUN_00407898` | 5 | `ZLibControl::zBufferAlloc` | loading | confirmed | Same body as macOS `ZLibControl::zBufferAlloc` (allocate on the buffer at `+0x44`); the `zipAlloc` thunk calls it. |
| `0x00407fd8` | `FUN_00407fd8` | 25 | `inflate_blocks` | library or compiler code | confirmed | zlib 1.1.3. Entry of `inflate_blocks` (called by `inflate` in the blocks state); its switch bodies sit at `0x4078b0`. |
| `0x00408700` | `FUN_00408700` | 687 | `inflate_codes` | library or compiler code | confirmed | zlib 1.1.3. `inflate_codes` state machine with the invalid literal/length and distance code errors. |
| `0x00408816` | `FUN_00408816` | 362 | `inflate_fast` | library or compiler code | confirmed | zlib 1.1.3. `inflate_fast`, called by `inflate_codes` when enough input and window remain. |
| `0x00408a88` | `FUN_00408a88` | 127 | `inflate_flush` | library or compiler code | confirmed | zlib 1.1.3. `inflate_flush`: copy the window to the output and update the check value. |
| `0x00408c87` | `FUN_00408c87` | 375 | `inflate` | library or compiler code | confirmed | zlib 1.1.3. `inflate`: the zlib header, dictionary and check-value state machine. |
| `0x004090c8` | `FUN_004090c8` | 379 | `huft_build` | library or compiler code | confirmed | zlib 1.1.3. `huft_build`: builds a Huffman decoding table from code lengths. |
| `0x00409533` | `FUN_00409533` | 165 | `inflate_trees_dynamic` | library or compiler code | confirmed | zlib 1.1.3. `inflate_trees_dynamic`: the literal/length and distance tree errors. |
| `0x00409630` | `FUN_00409630` | 73 | `inflate_trees_bits` | library or compiler code | confirmed | zlib 1.1.3. `inflate_trees_bits`: the dynamic bit lengths tree errors. |
| `0x00418fdf` | `FUN_00418fdf` | 47 | `ImeUi_IgnoreHotKey` | library or compiler code | confirmed | Windows only. DirectX SDK `ImeUi_IgnoreHotKey`: `VK_PROCESSKEY` messages matched against a ctrl, shift, key table; both message loops call it. |
| `0x0041994f` | `OOAnalyzer::UIMessageQueue::meth_0x41994f` | 273 | `OOAnalyzer::UIControl::drawIcon` | drawing | confirmed | Matches macOS `UIControl::drawIcon`: animated mixer at `+0x238`, else the image at `+0x21c`, else clear with a colour; called by `UIControl::draw`. |
| `0x00441e13` | `FUN_00441e13` | 504 | `ImeUi_ProcessMessage` | library or compiler code | confirmed | Windows only. DirectX SDK `ImeUi_ProcessMessage`: the `WM_IME_*` and input language messages with a trapped flag; called from `ZTApp::handleMessages`. |
| `0x00461047` | `FUN_00461047` | 180 | `OOAnalyzer::BFWorldMgr::instantiate` | loading | confirmed | Matches macOS `BFWorldMgr::instantiate` (`createManager`, then keep the name), at the same point of `initInstance`. |
| `0x004629af` | `FUN_004629af` | 129 | `msvc_std::final_insertion_sort_0x4629af` | library or compiler code | confirmed | `std::sort` final insertion sort over 48-byte `BFTerrainTypeInfo` (threshold 16); called by `loadTextures` after the sort loop. |
| `0x00462b01` | `FUN_00462b01` | 133 | `msvc_std::unguarded_insert_0x462b01` | library or compiler code | confirmed | Unguarded linear insert of one `BFTerrainTypeInfo` (compares the word at `+4`). |
| `0x00462c0c` | `FUN_00462c0c` | 129 | `msvc_std::linear_insert_0x462c0c` | library or compiler code | confirmed | Linear insert: shift the range right if the value goes first, else unguarded insert. |
| `0x00462dd4` | `FUN_00462dd4` | 41 | `D3DXMatrixOrtho` | library or compiler code | confirmed | Orthographic projection from width, height and near and far planes, at the macOS `D3DXMatrixOrtho` call in `setupRender`. |
| `0x00462eb2` | `FUN_00462eb2` | 35 | `D3DXVec3Cross` | library or compiler code | confirmed | Windows only (inside `LookAt`). Cross product of two 3-vectors. |
| `0x00462efe` | `FUN_00462efe` | 100 | `D3DXMatrixLookAt` | library or compiler code | confirmed | Look-at view matrix from eye, target and up, at the macOS `D3DXMatrixLookAt` call in `setupRender`. |
| `0x0046301a` | `FUN_0046301a` | 70 | `D3DXVec3Normalize` | library or compiler code | confirmed | Windows only (inside `LookAt`). Normalises a 3-vector, zero for a zero-length input. |
| `0x00463121` | `FUN_00463121` | 198 | `msvc_std::sort_loop_0x463121` | library or compiler code | confirmed | Introsort loop over `BFTerrainTypeInfo` with a heap sort fallback; called by `loadTextures`. |
| `0x0046328f` | `FUN_0046328f` | 5 | `msvc_std::sort_loop_tail_0x46328f` | library or compiler code | confirmed | Split-off epilogue of `0x463121`; only entered from it. |
| `0x0046329d` | `OOAnalyzer::BFTile::meth_0x46329d` | 42 | `msvc_std::map<int_int>::destructor_0x46329d` | library or compiler code | confirmed | Destructor of a `map<int,int>`: clear, then free the 24-byte head node. |
| `0x004632c5` | `FUN_004632c5` | 96 | `msvc_std::unguarded_partition_0x4632c5` | library or compiler code | confirmed | Unguarded partition around a pivot value, used by the sort loop. |
| `0x004633ed` | `FUN_004633ed` | 237 | `OOAnalyzer::BFTerrainTypeInfo::__as` | loading | confirmed | Matches macOS `BFTerrainTypeInfo::__as`: four words, the `map<int,int>`, one word and the string. |
| `0x00463c91` | `FUN_00463c91` | 180 | `OOAnalyzer::ZTMegatileMgr::instantiate` | loading | confirmed | Matches macOS `ZTMegatileMgr::instantiate`, at the same point of `initInstance`. |
| `0x004649aa` | `FUN_004649aa` | 192 | `OOAnalyzer::ZTThoughtMgr::instantiate` | loading | confirmed | Matches macOS `ZTThoughtMgr::instantiate`, at the same point of `initInstance`. |
| `0x004aa8eb` | `msvc_std::tree::meth_0x4aa8eb` | 163 | `msvc_std::tree24::_Insert_0x4aa8eb` | library or compiler code | confirmed | Red-black tree node insert and rebalance with 24-byte nodes; called by `msvc_std::tree24::_Insert`. |
| `0x004aad75` | `FUN_004aad75` | 74 | `msvc_std::vector<uint>::allocate_copy_0x4aad75` | library or compiler code | confirmed | Allocate n words and copy a range into them; same shape as `allocate_copy_0x4322c7`. |
| `0x004abfe3` | `FUN_004abfe3` | 3 | `BFResourcePtr::reset_0x4abfe3` | loading | confirmed | Assigns null through `0x4abfec`; same shape as `BFResourcePtr::reset_0x4ab9e3`. Used by `GXDynamicLLE::clear`. |
| `0x004abfec` | `OOAnalyzer::cls_0x4abfec::meth_0x4abfec` | 20 | `BFResourcePtr::assign_0x4abfec` | loading | confirmed | Same body as `BFResourcePtr::assign_0x4ab9ec`: `delref` old, store, add a reference. |
| `0x004ac023` | `FUN_004ac023` | 3 | `GXDynamicLLE::clear_tail_0x4ac023` | loading | confirmed | Split-off rest of `GXDynamicLLE::clear` (macOS: second resource release, then the buffers). |
| `0x004ac02d` | `FUN_004ac02d` | 3 | `BFResourcePtr::reset_0x4ac02d` | loading | confirmed | Assigns null through `0x4ac036`; second resource of `GXDynamicLLE::clear`. |
| `0x004ac036` | `OOAnalyzer::cls_0x4ac036::meth_0x4ac036` | 20 | `BFResourcePtr::assign_0x4ac036` | loading | confirmed | Same body as `BFResourcePtr::assign_0x4ab9ec`. |
| `0x004ac06d` | `FUN_004ac06d` | 20 | `GXDynamicLLE::clear_tail_0x4ac06d` | loading | confirmed | Split-off end of `GXDynamicLLE::clear`: zero two words, free the two buffers, as on macOS. |
| `0x004acd02` | `OOAnalyzer::GXCanvas::meth_0x4acd02` | 96 | `OOAnalyzer::GXCanvas::toRGBA` | drawing | confirmed | Same body as macOS `GXCanvas::toRGBA`: each channel through the masks at `+0x5c` to `+0x68`, scaled to 255. |
| `0x004ad060` | `FUN_004ad060` | 24 | `GXDynamicLLE::build_tail_0x4ad060` | loading | confirmed | Split-off epilogue of `GXDynamicLLE::build` (free the temporary vector, return success). |
| `0x004b1fdb` | `FUN_004b1fdb` | 33 | `msvc_std::copy<GXCanvas>_0x4b1fdb` | library or compiler code | confirmed | `std::copy` of 152-byte `GXCanvas` elements through `GXCanvas::__as`; used to erase vector ranges. |
| `0x004b2b70` | `switchD_004418b7::caseD_6` | 34 | `OOAnalyzer::ZTApp::handleMessages_tail_0x4b2b70` | interface | confirmed | Split-off `WM_ACTIVATE` case of `ZTApp::handleMessages`, reached from its jump table. |
| `0x004bde8e` | `FUN_004bde8e` | 49 | `msvc_std::tree28::_Buynode_value_0x4bde8e` | library or compiler code | confirmed | Takes a 32-byte node and copies a 12-byte value at `+0x10`; the caller then runs `_Insert_fixup`. |
| `0x004bdf14` | `OOAnalyzer::cls_0x4bdf14::cls_0x4bdf14` | 21 | `ZTAward::ZTAward_0x4bdf14` | loading | confirmed | Default constructor of two words and a string. ICF-shared: `ZTAward` in `ZTAwardMgr::start`, `ZTExpansionData` in `expansionselect::setup`. |
| `0x004bfde8` | `FUN_004bfde8` | 170 | `OOAnalyzer::BFResourceDir::find_tail_0x4bfde8` | loading | confirmed | Split-off loop and result copy of `BFResourceDir::find` (`0x4bfc2f`), entered only from it. |
| `0x004c6722` | `FUN_004c6722` | 3 | `BFResourcePtr::reset_0x4c6722` | loading | confirmed | Assigns null through `0x4c672b`; resource at `+4` of `GXImageBMP`. |
| `0x004c672b` | `OOAnalyzer::cls_0x4c672b::meth_0x4c672b` | 20 | `BFResourcePtr::assign_0x4c672b` | loading | confirmed | Same body as `BFResourcePtr::assign_0x4ab9ec`. |
| `0x004c6762` | `FUN_004c6762` | 15 | `OOAnalyzer::GXImageBMP::release_tail_0x4c6762` | drawing | confirmed | Split-off rest of `GXImageBMP::release`: free the buffer and zero the fields. |
| `0x004c6796` | `FUN_004c6796` | 3 | `BFResourcePtr::reset_0x4c6796` | loading | confirmed | Assigns null through `0x4c679f`; used by the `GXImageBMP` destructor. |
| `0x004c679f` | `OOAnalyzer::cls_0x4c679f::meth_0x4c679f` | 20 | `BFResourcePtr::assign_0x4c679f` | loading | confirmed | Same body as `BFResourcePtr::assign_0x4ab9ec`. |
| `0x004c67d6` | `FUN_004c67d6` | 3 | `OOAnalyzer::GXImageBMP::~GXImageBMP_tail_0x4c67d6` | drawing | confirmed | Split-off base destructor call of the `GXImageBMP` destructor at `0x4c677e`. |
| `0x004c67e6` | `FUN_004c67e6` | 2 | `OOAnalyzer::GXImageBMP::~GXImageBMP_tail_0x4c67e6` | drawing | confirmed | Split-off epilogue of the same destructor. |
| `0x004cc6d1` | `FUN_004cc6d1` | 10 | `msvc_crt::_mbsinc` | library or compiler code | confirmed | CRT `_mbsinc`: advance two bytes after a lead byte (`_mbctype`), else one. |
| `0x004d2c18` | `FUN_004d2c18` | 48 | `msvc_std::list<basic_string>::insert_0x4d2c18` | library or compiler code | confirmed | `list<string>` insert of a 20-byte node; used by `UIControl::addImageName`. |
| `0x004d2c90` | `OOAnalyzer::cls_0x402466::meth_0x4d2c90` | 200 | `msvc_std::vector<basic_string>::resize_0x4d2c90` | library or compiler code | confirmed | `vector<string>::resize` with a fill value, 12-byte elements; used by `UIControl::load`. |
| `0x004d2e2c` | `switchD_004d34f4::caseD_62` | 4 | `OOAnalyzer::UIElement::stringToPos_tail_0x4d2e2c` | loading | confirmed | Split-off `b` case of `UIElement::stringToPos`, reached from its jump table. |
| `0x004d2e3a` | `FUN_004d2e3a` | 281 | `OOAnalyzer::UIButton::load_tail_0x4d2e3a` | loading | confirmed | Split-off body of `UIButton::load` (image names per state, gray and select colours). |

## Stage 6: Boot and load, part 2

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x004d2fdb` | `OOAnalyzer::UIMessageQueue::meth_0x4d2fdb` | 658 | `OOAnalyzer::UIElement::load` | loading | confirmed | Matches macOS `UIElement::load`: same keys in the same order, `stringToPos`/`stringToSize`, help id list, timer and string data. |
| `0x004d3174` | `FUN_004d3174` | 58 | `OOAnalyzer::UIElement::stringToPos` | loading | confirmed | Matches macOS `UIElement::stringToPos`: a number, or one of the letters `b`, `c`, `l`, `r`, `t`. |
| `0x004d322a` | `FUN_004d322a` | 70 | `OOAnalyzer::UIElement::stringToSize` | loading | confirmed | Matches macOS `UIElement::stringToSize`: a number, or one of the letters `f` to `w`. |
| `0x004d3d0f` | `FUN_004d3d0f` | 14 | `OOAnalyzer::BFConfigFile::getIntIfPresent` | loading | confirmed | Windows only (inlined on macOS). `BFConfigFile::getInt` that writes the output only when the key is found; used by `UIGraph::load`. |
| `0x004d4071` | `OOAnalyzer::cls_0x406200::meth_0x406200` | 33 | `OOAnalyzer::BFApp::loadCursor` | loading | confirmed | Windows only. `LoadImageA` of a cursor from each `BFApp` resource DLL in turn; used by the three `initCursors` functions. |
| `0x004f0497` | `OOAnalyzer::ZTScenarioMgr::meth_0x4f0497` | 13 | `OOAnalyzer::BFScenarioMgr::getStory` | loading | confirmed | Reads `story` from `[desc]` in the scenario config; its text goes to element `0x102f`, where macOS `displayScenarioInfo` uses `BFScenarioMgr::getStory`. |
| `0x004f2826` | `switchD_00523add::caseD_3` | 5 | `OOAnalyzer::GXImageBMP::draw_tail_0x4f2826` | drawing | confirmed | Split-off switch case of `GXImageBMP::draw`, reached from its jump table (copy one pixel byte). |
| `0x004f2832` | `meth_0x4f2832` | 4 | `OOAnalyzer::GXImageBMP::draw_tail_0x4f2832` | drawing | confirmed | Split-off switch case of `GXImageBMP::draw`, reached from its jump table; falls into `0x4f2826`. |
| `0x004f2976` | `FUN_004f2976` | 62 | `ImeUi_FinalizeString` | library or compiler code | confirmed | Windows only. DirectX SDK `ImeUi_FinalizeString`: posts the composition string as `WM_CHAR`, then cancels it with `ImmNotifyIME`; run on save, load and unfocus. |
| `0x004fced4` | `FUN_004fced4` | 89 | `msvc_std::uninitialized_copy<basic_string>_0x4fced4` | library or compiler code | confirmed | Uninitialized copy of 12-byte string elements; used by `vector<string>::resize` and push back. |
| `0x0050f5fc` | `FUN_0050f5fc` | 9 | `ZTUI::heliinfo::hide` | interface | confirmed | Hides element `0x578` (helicopter panel). `ZTUI::init` calls it where macOS calls the identical `heliinfo::init`; also the helicopter deselect branch. |
| `0x0050f720` | `OOAnalyzer::UIMessageQueue::meth_0x50f720` | 88 | `OOAnalyzer::UILayout::load` | loading | confirmed | Matches macOS `UILayout::load(BFConfigFile&)`: `loadInfo`, `getBlocks`, `loadElement` for every block but `LayoutInfo`, `dirty`. |
| `0x0050f9df` | `OOAnalyzer::UIMessageQueue::cls_0x630ddc` | 56 | `OOAnalyzer::UILayout::UILayout` | interface | confirmed | `UILayout` constructor: `UIElement` base, list head, `UILayout` vtable; `BFUIMgr::load` calls it where macOS does. |
| `0x0050fc7e` | `FUN_0050fc7e` | 15 | `OOAnalyzer::BFConfigFile::getStringIfPresent` | loading | confirmed | Windows only (inlined on macOS). `BFConfigFile::getString` that writes the output only when the key is found; used by `UIElement::load`. |
| `0x0050fe71` | `OOAnalyzer::cls_0x52cf40::virt_meth_0x49a110` | 6 | `OOAnalyzer::UILayout::loadInfo` | loading | confirmed | Matches macOS `UILayout::loadInfo`: forwards to `UIElement::load`. |
| `0x0051071c` | `FUN_0051071c` | 56 | `msvc_crt::_mbsstr` | library or compiler code | confirmed | CRT `_mbsstr`: `strstr` without a multibyte code page, else a lead-byte aware search with `_mbsinc`. |
| `0x00510a60` | `OOAnalyzer::cls_0x52c3ac::cls_0x52c3ac` | 23 | `OOAnalyzer::UIText::UIText` | interface | confirmed | `UIText` constructor: `UIControl` base, `IScroller` fields, canvas and `UIText` vtables; used by the message queue constructor. |
| `0x00510cee` | `FUN_00510cee` | 68 | `OOAnalyzer::UIEditableText::UIEditableText` | interface | confirmed | Matches macOS `UIEditableText::UIEditableText`: `UIControl` base, string member, same fields and flag `0x8000`. |
| `0x00510f33` | `FUN_00510f33` | 29 | `OOAnalyzer::UIStatusImage::create` | interface | confirmed | Matches macOS `UIStatusImage::create` (allocate and construct); only referenced as data, from the type registrations. |
| `0x00511c33` | `FUN_00511c33` | 27 | `msvc_std::search_0x511c33` | library or compiler code | confirmed | `std::search` of one character range in another; used by the `Bold` search in `BFFontDescription::create`. |
| `0x00511d10` | `FUN_00511d10` | 63 | `msvc_crt::_mbsnbcpy` | library or compiler code | confirmed | CRT `_mbsnbcpy`: `strncpy` without a multibyte code page, else a lead-byte aware byte-count copy with zero padding. |
| `0x0051202a` | `OOAnalyzer::ZTScenarioTimer::meth_0x51202a` | 207 | `msvc_std::basic_string<>::replace_0x51202a` | library or compiler code | confirmed | `string::replace` of a range with a range (shift the tail, grow if needed); used to remove `Bold` from a font name. |
| `0x005120dc` | `FUN_005120dc` | 18 | `msvc_std::search_tail_0x5120dc` | library or compiler code | confirmed | Split-off inner comparison loop of `search_0x511c33`. |
| `0x00512275` | `FUN_00512275` | 9 | `OOAnalyzer::UIImageSet::create` | interface | confirmed | Matches macOS `UIImageSet::create` (allocate and construct); only referenced as data, from the type registrations. |
| `0x00512838` | `FUN_00512838` | 62 | `ZTUI::startup::init` | interface | confirmed | Matches macOS `ZTUI::startup::init`: `checkLastFile`, product version text, `useAnimation` by expansion. |
| `0x00512901` | `FUN_00512901` | 56 | `ZTUI::zooitems::init` | interface | confirmed | Matches macOS `ZTUI::zooitems::init`: clear the update group list, `setDownloadState(0)`, `useAnimation`. |
| `0x00512970` | `FUN_00512970` | 1197 | `setDownloadState` | interface | confirmed | The two-argument `setDownloadState`: same element ids and string ids `0x2d5b`-`0x2d60` as macOS; `setDownloadState(int)` calls it with 1. |
| `0x00512c97` | `FUN_00512c97` | 369 | `findMaps` | loading | confirmed | Matches macOS `findMaps`: scan the freeform `.cfg` files, collect `mapInfo_t` entries, fill the map list; last call of `mapselect::init`. |
| `0x00513105` | `FUN_00513105` | 118 | `ZTUI::mapselect::init` | interface | confirmed | Matches macOS `ZTUI::mapselect::init`: read `MSMinCash` and `MSMaxCash`, then `findMaps`. |
| `0x00513273` | `OOAnalyzer::cls_0x513273::cls_0x513273` | 91 | `OOAnalyzer::mapInfo_t::mapInfo_t` | loading | confirmed | Copy constructor of the 40-byte map entry (three strings and a word) that `findMaps` collects; macOS names it `mapInfo_t`. |
| `0x00513354` | `OOAnalyzer::cls_0x513354::meth_0x513354` | 176 | `msvc_std::vector<mapInfo_t>::insert_n_0x513354` | library or compiler code | confirmed | `vector<mapInfo_t>` insert with reallocation, 40-byte elements; called by `findMaps` when full. |
| `0x00513512` | `FUN_00513512` | 401 | `ZTUI::help::init` | interface | confirmed | Matches macOS `ZTUI::help::init`: build a set of `BFHelpTopic` from the `help` configs and fill the topic list. |
| `0x00513a12` | `FUN_00513a12` | 9 | `ZTUI::colorreplace::init` | interface | confirmed | Matches macOS `ZTUI::colorreplace::init` (hide one element), at the same point of `ZTUI::init`. |
| `0x00513a2d` | `OOAnalyzer::cls_0x513a2d::cls_0x513a2d` | 56 | `msvc_std::set<BFHelpTopic>::set<BFHelpTopic>` | library or compiler code | confirmed | Empty-tree constructor of the `BFHelpTopic` set (52-byte nodes) built by `help::init`. |
| `0x00513a7d` | `OOAnalyzer::cls_0x513a2d::meth_0x513a7d` | 38 | `msvc_std::set<BFHelpTopic>::_Erase_0x513a7d` | library or compiler code | confirmed | Recursive subtree erase of the `BFHelpTopic` set (three strings per node). |
| `0x00513adb` | `FUN_00513adb` | 20 | `OOAnalyzer::PoolAlloc::deallocate_n_52` | library or compiler code | confirmed | Frees `count` 52-byte elements to the freelist or `operator delete`; same shape as the other `deallocate_n` functions. |
| `0x00513b14` | `OOAnalyzer::cls_0x513354::meth_0x513b14` | 134 | `msvc_std::vector<mapInfo_t>::erase_range_0x513b14` | library or compiler code | confirmed | `vector<mapInfo_t>::erase(first, last)`; `findMaps` clears the vector with it. |
| `0x00513b63` | `OOAnalyzer::cls_0x513a2d::meth_0x513b63` | 201 | `msvc_std::set<BFHelpTopic>::insert_unique_0x513b63` | library or compiler code | confirmed | Unique insert into the `BFHelpTopic` set, comparing with `topicCompare`, as the macOS `insert_one`. |
| `0x00513c7d` | `FUN_00513c7d` | 112 | `msvc_std::set<BFHelpTopic>::_Buynode_value_0x513c7d` | library or compiler code | confirmed | Allocates a set node and copies the three `BFHelpTopic` strings. |
| `0x00513d56` | `FUN_00513d56` | 247 | `topicCompare` | interface | confirmed | Matches the `topicCompare` call of the macOS `BFHelpTopic` insert: orders `About`, `Support`, `Quick start` first, then by title. |
| `0x00513e81` | `FUN_00513e81` | 10 | `OOAnalyzer::BFHelpTopic::compare_lt` | interface | confirmed | Windows only (inlined on macOS). `BFHelpTopic` less-than: passes both titles and both ids to `topicCompare`. |
| `0x0051404c` | `FUN_0051404c` | 96 | `msvc_std::_Construct<BFHelpTopic>_0x51404c` | library or compiler code | confirmed | Null-checked copy construction of one `BFHelpTopic` into a node. |
| `0x005145dc` | `OOAnalyzer::ZTScenarioTimer::meth_0x5145dc` | 98 | `msvc_std::basic_string<>::find_0x5145dc` | library or compiler code | confirmed | `string::find(const char*, pos, n)`: returns the offset or -1; used by `initInstance` and the cash and admission edit boxes. |
| `0x00514998` | `OOAnalyzer::cls_0x514998::meth_0x514998` | 114 | `msvc_std::tree20::insert_unique_0x514998` | library or compiler code | confirmed | Unique insert into a tree with 20-byte nodes and a 16-bit key; called by `ZTApp::initInstance`. |
| `0x00514afa` | `FUN_00514afa` | 45 | `msvc_std::tree20::_Buynode_value_0x514afa` | library or compiler code | confirmed | Allocates a 20-byte tree node and copies the 16-bit value; called by `insert_unique_0x514998`. |
| `0x00514b27` | `FUN_00514b27` | 201 | `parseConfig` | loading | confirmed | Matches macOS `parseConfig` (credits): read the `ui/credits` configs, collect the page layouts, set the loaded flag. |
| `0x00514d72` | `FUN_00514d72` | 12 | `ZTUI::credits::init` | interface | confirmed | Matches macOS `ZTUI::credits::init`: clear the flags, hide element `0x28`, `parseConfig`. |
| `0x00514e63` | `OOAnalyzer::cls_0x514e63::meth_0x514e63` | 10 | `UICallbackMgr::addSelectAction` | interface | confirmed | Windows only. `UICallbackMgr::addAction` on the map at `+0x14`, the one `UIControl::selectTrigger` runs. |
| `0x00515236` | `FUN_00515236` | 61 | `ZTUI::hirestaff::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::hirestaff::addCallbacks`: same element ids in the same order. |
| `0x005154b7` | `FUN_005154b7` | 19 | `ZTUI::staffplaque::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::staffplaque::addCallbacks`: same element ids. |
| `0x00515503` | `FUN_00515503` | 61 | `ZTUI::multianimal::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::multianimal::addCallbacks`: same element ids. |
| `0x0051560c` | `FUN_0051560c` | 55 | `ZTUI::multiguest::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::multiguest::addCallbacks`: same element ids. |
| `0x005156fa` | `FUN_005156fa` | 79 | `ZTUI::multistaff::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::multistaff::addCallbacks`: same element ids. |
| `0x005164a8` | `OOAnalyzer::cls_0x514e63::meth_0x5164a8` | 10 | `UICallbackMgr::addHideAction` | interface | confirmed | Windows only. `UICallbackMgr::addAction` on the map at `+0x68`, the one `UIElement::hide` runs. |
| `0x005167af` | `OOAnalyzer::cls_0x514e63::meth_0x5167af` | 10 | `UICallbackMgr::addShowAction` | interface | confirmed | Windows only. `UICallbackMgr::addAction` on the map at `+0x8`, the one `UIElement::show` runs. |
| `0x00516ad7` | `FUN_00516ad7` | 9 | `ZTUI::tankmodify::hide` | interface | confirmed | Hides element `0x22b4`; called by `tankmodify::init` where macOS calls `tankmodify::hide`. Second function of that name. |
| `0x00516aef` | `FUN_00516aef` | 9 | `ZTUI::filterinfo::hide` | interface | confirmed | Matches macOS `ZTUI::filterinfo::hide` (element `0x2e`); called by `filterinfo::update`, deselect and `ZTUI::init`. |
| `0x00516ce2` | `FUN_00516ce2` | 37 | `ZTUI::colorreplace::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::colorreplace::addCallbacks`: 24 ids from `0x961`, 2 from `0x99d`, then `0x12e` show and hide. |
| `0x00516d65` | `FUN_00516d65` | 19 | `ZTUI::help::addCallbacks` | interface | confirmed | Matches macOS `ZTUI::help::addCallbacks`: `0x26` show and hide, then `0x6d63` (`clickTopicList`). |

## Stage 7: Boot and load, part 3

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x0051706c` | `FUN_0051706c` | 43 | `ZTUI::tankmodify::addCallbacks` | interface | confirmed | `ZTUI::addCallbacks` calls it where macOS calls this; same seven action ids from `0x1305` to `0x1315`, one handler. |
| `0x00517609` | `FUN_00517609` | 13 | `ZTUI::infoplaque::addCallbacks` | interface | confirmed | `ZTUI::addCallbacks` calls it where macOS calls this; show and hide callbacks for `0x1b`. |
| `0x0051763a` | `FUN_0051763a` | 13 | `ZTUI::keeperinfo::addCallbacks` | interface | confirmed | `ZTUI::addCallbacks` calls it where macOS calls this; show and hide callbacks for `0x1c`. |
| `0x0051766b` | `FUN_0051766b` | 13 | `ZTUI::messagebox::addCallbacks` | interface | confirmed | `ZTUI::addCallbacks` calls it where macOS calls this; show and hide callbacks for `0x1d`. |
| `0x0051769c` | `FUN_0051769c` | 37 | `ZTUI::scenario::addCallbacks` | interface | confirmed | `ZTUI::addCallbacks` calls it where macOS calls this; same ids `0xc352`, `0xc358`, `0xc359` and `0x20` show and hide. |
| `0x00517cd3` | `OOAnalyzer::BFUIMgr::meth_0x517cd3` | 37 | `OOAnalyzer::BFUIMgr::addElement` | interface | confirmed | Null check, then appends to the element list; called by `BFUIMgr::load` as macOS `addElement`. |
| `0x00517d93` | `OOAnalyzer::BFUIMgr::meth_0x517d93` | 109 | `OOAnalyzer::BFUIMgr::addElementToMap` | interface | confirmed | Inserts the element into the id map, logs a duplicate id; macOS `addElementToMap` has the same shape. |
| `0x005191b7` | `FUN_005191b7` | 546 | `ZTUI::habitatinfo::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides four elements with flag `0x10`, fills the icon-name map, clears the habitat. |
| `0x0051981b` | `FUN_0051981b` | 32 | `ZTUI::multiguest::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides the panel, caches six buttons and their colours. |
| `0x0051987a` | `FUN_0051987a` | 32 | `ZTUI::multistaff::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides the panel, caches nine buttons and their colours. |
| `0x005198d9` | `FUN_005198d9` | 9 | `ZTUI::ncbuildinginfo::hide` | interface | confirmed | Hides element `0x14`; called on deselect and at the `ncbuildinginfo::init` position, which has the same body on macOS. |
| `0x005198f4` | `FUN_005198f4` | 39 | `ZTUI::animalinfo::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides three elements, two with flag `0x10`. |
| `0x00519940` | `FUN_00519940` | 9 | `ZTUI::buyh::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides one element. |
| `0x0051995b` | `FUN_0051995b` | 9 | `ZTUI::terraform::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides one element. |
| `0x00519976` | `FUN_00519976` | 188 | `ZTUI::hirestaff::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; disables `0xe1a` and `0xe1c`, hides the panel, picks a random sex string. |
| `0x00519aba` | `FUN_00519aba` | 32 | `ZTUI::multianimal::init` | interface | confirmed | `ZTUI::init` calls it where macOS calls this; hides the panel, caches six buttons and their colours. |
| `0x00519f4e` | `OOAnalyzer::cls_0x519f4e::cls_0x519f4e` | 45 | `msvc_std::pair<int,basic_string>::ctor_0x519f4e` | library or compiler code | confirmed | `ZTUI::general::init`'s id-to-string map (32-byte nodes), as macOS `map<int, basic_string>`. Builds the pair from a key and a string. |
| `0x00519fb2` | `OOAnalyzer::BFTile::meth_0x519fb2` | 265 | `msvc_std::map<int,basic_string>::insert_hint_0x519fb2` | library or compiler code | confirmed | `ZTUI::general::init`'s id-to-string map (32-byte nodes), as macOS `map<int, basic_string>`. Insert with a hint position. |
| `0x0051a040` | `OOAnalyzer::BFTile::meth_0x51a040` | 23 | `msvc_std::map<int,basic_string>::insert_hint_wrapper_0x51a040` | library or compiler code | confirmed | `ZTUI::general::init`'s id-to-string map (32-byte nodes), as macOS `map<int, basic_string>`. Forwards to the hinted insert. |
| `0x0051a13b` | `FUN_0051a13b` | 94 | `msvc_std::map<int,basic_string>::_Buynode_value_0x51a13b` | library or compiler code | confirmed | `ZTUI::general::init`'s id-to-string map (32-byte nodes), as macOS `map<int, basic_string>`. Allocates a node and copies the pair in. |
| `0x0051a1e4` | `OOAnalyzer::BFTile::meth_0x51a1e4` | 53 | `msvc_std::map<int,basic_string>::_Insert_0x51a1e4` | library or compiler code | confirmed | `ZTUI::general::init`'s id-to-string map (32-byte nodes), as macOS `map<int, basic_string>`. Node insert and red-black rebalance. |
| `0x0051a268` | `OOAnalyzer::cls_0x51a268::cls_0x51a268` | 44 | `msvc_std::pair<int,basic_string>::copy_ctor_0x51a268` | library or compiler code | confirmed | `ZTUI::general::init`'s id-to-string map (32-byte nodes), as macOS `map<int, basic_string>`. Copies key and string. |
| `0x0051dee9` | `FUN_0051dee9` | 25 | `OOAnalyzer::BFUIMgr::instantiate` | loading | confirmed | Matches macOS `BFUIMgr::instantiate`: loads string `0x5600` and stores its value as a flag. |
| `0x0051df3f` | `FUN_0051df3f` | 192 | `OOAnalyzer::BFScriptMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTScriptMgr` once. |
| `0x0051e103` | `FUN_0051e103` | 183 | `OOAnalyzer::ZTResearchMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTResearchMgr` once. |
| `0x0051e972` | `OOAnalyzer::BFUIMgr::meth_0x51e972` | 614 | `OOAnalyzer::BFUIMgr::getSounds` | sound | confirmed | Called by `BFUIMgr::start`; checks the sound manager and loads the UI wav files into a map, as macOS `getSounds`. |
| `0x0051efcd` | `FUN_0051efcd` | 283 | `OOAnalyzer::BFEntity::initSelectionGraphics` | drawing | confirmed | Matches macOS: builds mixers from the small, medium and large selection animations, after `ZTShowMgr`. |
| `0x0051f411` | `FUN_0051f411` | 192 | `OOAnalyzer::ZTShowMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTShowMgr` once. |
| `0x005205d8` | `OOAnalyzer::cls_0x5205d8::cls_0x5205d8` | 124 | `msvc_std::list<UBEntry>::default_ctor_0x5205d8` | library or compiler code | confirmed | Allocates a 72-byte head node for the undo buffer's list in the `ZTMapView` constructor. |
| `0x00520a08` | `OOAnalyzer::ZTMessageQueue::cls_0x631e94` | 104 | `OOAnalyzer::ZTMessageQueue::ZTMessageQueue` | interface | confirmed | Called by `CreateZTMessageQueue`: `UIText` base, message deque, vtable, reads `minimumMessageInterval`. |
| `0x00520b94` | `OOAnalyzer::cls_0x520b94::cls_0x520b94` | 94 | `msvc_std::deque<UIMessage>::ctor_0x520b94` | library or compiler code | confirmed | Deque constructor with 32-byte elements in 512-byte blocks; built in the message queue constructor. |
| `0x00520e24` | `OOAnalyzer::AI_cls_0x404fd6::cls_0x404fd6` | 47 | `msvc_std::pair<basic_string,GXRGB>::ctor_0x520e24` | library or compiler code | confirmed | Minimap colour map (name to 3-byte colour, 32-byte nodes), macOS `map<basic_string, GXRGB>`. Builds the pair from a string and a colour. |
| `0x00520e96` | `OOAnalyzer::cls_0x520e96::cls_0x520e96` | 48 | `msvc_std::pair<basic_string,GXRGB>::copy_ctor_0x520e96` | library or compiler code | confirmed | Minimap colour map (name to 3-byte colour, 32-byte nodes), macOS `map<basic_string, GXRGB>`. Copies string and colour. |
| `0x00520f5c` | `FUN_00520f5c` | 100 | `msvc_std::map<basic_string,GXRGB>::_Buynode_value_0x520f5c` | library or compiler code | confirmed | Minimap colour map (name to 3-byte colour, 32-byte nodes), macOS `map<basic_string, GXRGB>`. Allocates a node and copies the pair in. |
| `0x0052101a` | `OOAnalyzer::BFTile::meth_0x52101a` | 292 | `msvc_std::map<basic_string,GXRGB>::insert_hint_0x52101a` | library or compiler code | confirmed | Minimap colour map (name to 3-byte colour, 32-byte nodes), macOS `map<basic_string, GXRGB>`. Insert with a hint position. |
| `0x005210c0` | `OOAnalyzer::BFTile::meth_0x5210c0` | 23 | `msvc_std::map<basic_string,GXRGB>::insert_hint_wrapper_0x5210c0` | library or compiler code | confirmed | Minimap colour map (name to 3-byte colour, 32-byte nodes), macOS `map<basic_string, GXRGB>`. Forwards to the hinted insert. |
| `0x005210f8` | `FUN_005210f8` | 148 | `OOAnalyzer::ZTMiniMap::load_tail_0x5210f8` | loading | confirmed | Split-off colour-reading loop of `ZTMiniMap::load` (`color` int lists into the map), as in macOS. |
| `0x00521297` | `OOAnalyzer::BFTile::meth_0x521297` | 61 | `msvc_std::map<basic_string,GXRGB>::_Insert_0x521297` | library or compiler code | confirmed | Minimap colour map (name to 3-byte colour, 32-byte nodes), macOS `map<basic_string, GXRGB>`. Node insert and red-black rebalance. |
| `0x00522887` | `OOAnalyzer::cls_0x522887::meth_0x522887` | 7 | `OOAnalyzer::GXImage::ySize_0x522887` | drawing | confirmed | Null-checked forward to image vtable `+0x18`, `GXImageBMP::ySize`. |
| `0x005228a3` | `OOAnalyzer::cls_0x522887::meth_0x5228a3` | 7 | `OOAnalyzer::GXImage::xSize_0x5228a3` | drawing | confirmed | Null-checked forward to image vtable `+0x14`, `GXImageBMP::xSize`. |
| `0x005229bf` | `FUN_005229bf` | 2 | `OOAnalyzer::GXImage::~GXImage_tail_0x5229bf` | drawing | confirmed | Split-off epilogue of the `GXImage` destructor at `0x522984`. |
| `0x005229c1` | `FUN_005229c1` | 39 | `OOAnalyzer::ZTAdvTerrainMgr::loadTextures_tail_0x5229c1` | loading | confirmed | Split-off cleanup and return of `loadTextures`, jumped to after its `GXImage` is destroyed. |
| `0x005232ad` | `FUN_005232ad` | 26 | `loadImage` | loading | confirmed | Entry of the image-to-LLE function: three arguments from `start2D`, then the steps of macOS `loadImage`. |
| `0x005232fa` | `OOAnalyzer::cls_0x5232fa::meth_0x5232fa` | 7 | `OOAnalyzer::GXImage::ySize_0x5232fa` | drawing | confirmed | Same body as `ySize_0x522887`; called first in `loadImage`, as macOS calls `ySize`. |
| `0x0052330a` | `FUN_0052330a` | 4 | `loadImage_tail_0x52330a` | loading | confirmed | Split-off middle of `loadImage`: the `xSize` call, then on to the rest of the body. |
| `0x00523316` | `OOAnalyzer::cls_0x5232fa::meth_0x523316` | 7 | `OOAnalyzer::GXImage::xSize_0x523316` | drawing | confirmed | Same body as `xSize_0x5228a3`; called second in `loadImage`. |
| `0x00523480` | `FUN_00523480` | 2 | `OOAnalyzer::GXImage::~GXImage_tail_0x523480` | drawing | confirmed | Split-off epilogue of the `GXImage` destructor at `0x523445`. |
| `0x00523482` | `FUN_00523482` | 6 | `loadImage_tail_0x523482` | loading | confirmed | Split-off epilogue of `loadImage`. |
| `0x005234c0` | `OOAnalyzer::GXImageBMP::cls_0x63585c` | 10 | `OOAnalyzer::GXImageBMP::GXImageBMP` | drawing | confirmed | Sets the `GXImageBMP` vtable, zeroes the members, calls `release`; used by `GXImage::attempt`. |
| `0x00523ae4` | `switchD_00523add::caseD_2` | 55 | `OOAnalyzer::GXImageBMP::draw_tail_0x523ae4` | drawing | confirmed | Split-off switch case (2 bytes per pixel) of `GXImageBMP::draw`, ending in its surface unlock. |
| `0x00523e33` | `OOAnalyzer::BFTerrainTypeInfo::cls_0x630d38` | 72 | `OOAnalyzer::BFTerrainTypeInfo::BFTerrainTypeInfo` | loading | confirmed | Default constructor: sets the vtable and members; built in `loadTextures` to size the terrain vector. |
| `0x00523eff` | `FUN_00523eff` | 198 | `msvc_std::vector<BFTerrainTypeInfo>::resize_0x523eff` | library or compiler code | confirmed | Truncates or grows the 48-byte element vector, as macOS `loadTextures` calls `resize`. |
| `0x00523f6d` | `FUN_00523f6d` | 166 | `msvc_std::vector<BFTerrainTypeInfo>::insert_n_0x523f6d` | library or compiler code | confirmed | Reallocating insert of n copies, 48-byte elements; only called by the resize. |
| `0x005240b7` | `OOAnalyzer::BFTerrainTypeInfo::cls_0x630d38` | 127 | `OOAnalyzer::BFTerrainTypeInfo::BFTerrainTypeInfo` | loading | confirmed | Copy constructor (second of that name): copies members, map and string. |
| `0x005243e8` | `FUN_005243e8` | 183 | `OOAnalyzer::BFScenarioMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTScenarioMgr` once. |
| `0x005252ea` | `FUN_005252ea` | 178 | `OOAnalyzer::BFTerrainMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTAdvTerrainMgr` once. |
| `0x00525657` | `FUN_00525657` | 183 | `OOAnalyzer::ZTMarketingMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTMarketingMgr` once. |
| `0x0052585e` | `FUN_0052585e` | 174 | `OOAnalyzer::BFAIMgr::instantiate` | loading | confirmed | `ZTApp::initInstance` calls it in macOS instantiate order; creates `GLOBAL_ZTAIMgr` once. |
| `0x0052770b` | `FUN_0052770b` | 53 | `DSCreate8` | sound | confirmed | Windows side of macOS `DSCreate8`: `CoCreateInstance` and `Initialize`; same call slot in `createDirectSound`. |
| `0x00527751` | `OOAnalyzer::BFSndMgr::meth_0x4c9c90` | 81 | `OOAnalyzer::DX8SndMgr::createDirectSound` | sound | confirmed | Matches macOS: create, set cooperative level 2, set primary buffer format, release on failure. |
| `0x005277f1` | `OOAnalyzer::cls_0x4fca44::cls_0x4fca44` | 203 | `msvc_std::vector<ZTExpansionData>::resize_0x5277f1` | library or compiler code | confirmed | Truncates or grows the 20-byte element expansion vector in `ZTUI::expansionselect::setup`. |
| `0x0052786a` | `FUN_0052786a` | 76 | `inflate_blocks_new` | library or compiler code | confirmed | zlib 1.1.3: allocates state, huffman space and window, then `inflate_blocks_reset`. |
| `0x005278e5` | `FUN_005278e5` | 96 | `inflateInit2_` | library or compiler code | confirmed | zlib 1.1.3: version and stream size check, window bits, `inflate_blocks_new`, `inflateReset`. |

Also renamed outside this stage's targets, so the split-off fragments have a named parent:
`0x523326` `loadImage` to `loadImage_tail_0x523326` (the body of `loadImage`, whose entry is `0x5232ad`), and
the two destructors `0x522984` and `0x523445` to `OOAnalyzer::GXImage::~GXImage_0x522984` and `_0x523445`.

## Stage 8: Boot and load, part 4

| Address | Old name | Instr | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `0x00527a6f` | `FUN_00527a6f` | 192 | `OOAnalyzer::BFGameMgr::instantiate` | loading | confirmed | Matches macOS `BFGameMgr::instantiate`: `BFMgr::createManager` once, then copies the name string; creates `GLOBAL_ZTGameMgr`. |
| `0x00527bf9` | `OOAnalyzer::BFSndMgr::meth_0x4c9e40` | 114 | `OOAnalyzer::DX8SndMgr::setPrimaryBufferFormat` | sound | confirmed | Matches macOS `DX8SndMgr::setPrimaryBufferFormat`: create the primary buffer, `SetFormat`, release; its log strings give the name. |
| `0x00527f39` | `FUN_00527f39` | 192 | `OOAnalyzer::BFSoundMgr::instantiate` | loading | confirmed | Matches macOS `BFSoundMgr::instantiate`: same shape as `BFGameMgr::instantiate`; creates `GLOBAL_DX8SndMgr`. |
| `0x00529d8c` | `OOAnalyzer::cls_0x529d8c::meth_0x529d8c` | 46 | `msvc_std::vector<FileFindEntry>::erase_range_0x529d8c` | library or compiler code | confirmed | Range erase of 264-byte elements in `dirSearch`'s static vector, the `resize(0)` half that macOS does on `FileFindEntry`. |
| `0x00529f78` | `FUN_00529f78` | 229 | `msvc_std::vector<basic_string>::insert_range_0x529f78` | library or compiler code | confirmed | Range insert of strings in `BFResourceMgr::addPath`, appending the second file search to the first. |
| `0x0052a08c` | `FUN_0052a08c` | 149 | `msvc_std::vector<basic_string>::ctor_range_0x52a08c` | library or compiler code | confirmed | Constructs a string vector from a range in `addPath`, at the place of the macOS range `init`. |
| `0x0052a3b5` | `FUN_0052a3b5` | 160 | `msvc_std::sort_loop_0x52a3b5` | library or compiler code | confirmed | Introsort loop over strings (16-element cutoff, depth limit, heap fallback) in `addPath`'s sort. |
| `0x0052a3e3` | `FUN_0052a3e3` | 123 | `msvc_std::final_insertion_sort_0x52a3e3` | library or compiler code | confirmed | Insertion sort pass that follows the sort loop, split at 16 elements. |
| `0x0052a420` | `FUN_0052a420` | 115 | `msvc_std::swap<basic_string>_0x52a420` | library or compiler code | confirmed | Swaps two strings; `addPath` calls it from both ends to reverse the sorted list, as macOS does. |
| `0x0052a515` | `FUN_0052a515` | 140 | `msvc_std::unguarded_insert_0x52a515` | library or compiler code | confirmed | Unguarded insert of a string, used by both insertion sorts. |
| `0x0052a5bf` | `FUN_0052a5bf` | 136 | `msvc_std::linear_insert_0x52a5bf` | library or compiler code | confirmed | Guarded insert: shifts the range up when the value is below the first element, else the unguarded insert. |
| `0x0052a6b7` | `OOAnalyzer::cls_0x529d8c::meth_0x52a6b7` | 278 | `msvc_std::vector<FileFindEntry>::insert_n_0x52a6b7` | library or compiler code | confirmed | `insert(pos, n, value)` of 264-byte elements, the `resize` growth half in `dirSearch`. |
| `0x0052a7aa` | `FUN_0052a7aa` | 123 | `msvc_std::unguarded_partition_0x52a7aa` | library or compiler code | confirmed | Partitions strings around a pivot for the sort loop. |
| `0x0052a96c` | `FUN_0052a96c` | 170 | `msvc_std::median_0x52a96c` | library or compiler code | confirmed | Returns the median of three strings, the sort loop's pivot. |
| `0x0052ab2c` | `OOAnalyzer::cls_0x529d8c::meth_0x52ab2c` | 81 | `msvc_std::vector<FileFindEntry>::insert_overflow_0x52ab2c` | library or compiler code | confirmed | Reallocating path of the `FileFindEntry` `push_back` in `dirSearch`; called only when the vector is full. |
| `0x0052ad73` | `OOAnalyzer::ZTApp::meth_0x52ad73` | 52 | `OOAnalyzer::BFApp::loadBitmap` | loading | confirmed | Windows only; `LoadImageA` bitmap by id from the language then resource DLLs, like `BFApp::loadCursor`. |
| `0x0052b680` | `OOAnalyzer::cls_0x52b680::cls_0x52b680` | 56 | `msvc_std::multimap<uint,BFResourcePtr>::ctor_0x52b680` | library or compiler code | confirmed | Constructor of the 40-byte-node tree at `BFResourceMgr` +0xc; macOS builds a `multimap<uint,BFResourcePtr>` there. |
| `0x0052b6d0` | `FUN_0052b6d0` | 186 | `splitPath` | loading | confirmed | Matches macOS `splitPath`: splits on `;` into a string vector, skipping empty parts, in the `BFResourceMgr` constructor. |
| `0x00533952` | `FUN_00533952` | 35 | `msvc_crt::strcat` | library or compiler code | confirmed | CRT `strcat`: finds the end of the first string, then copies the second a word at a time. |
| `0x00533cc0` | `FUN_00533cc0` | 32 | `BFCPUSPEED::startTiming` | loading | confirmed | Windows only; returns -1 without CPUID, else stores negated tick and time-stamp counts before `GetCPUSpeed` sleeps. |
| `0x00533fe6` | `FUN_00533fe6` | 50 | `OOAnalyzer::GXGraphicsMgr::instantiate` | loading | confirmed | Matches macOS `GXGraphicsMgr::instantiate`: allocates once, `GXVideoManager` constructor, zeroed fields and a tree. |
| `0x0053407d` | `OOAnalyzer::cls_0x53407d::cls_0x53407d` | 24 | `OOAnalyzer::GXVideoManager::GXVideoManager` | drawing | confirmed | Matches macOS `GXVideoManager::GXVideoManager`: two `GXCanvas` members, then the same zeroed fields. |
| `0x00534288` | `FUN_00534288` | 139 | `initIME` | loading | confirmed | Windows only; `BFApp::initInstance` calls it: sets up ImeUi, loads the IME DLL and reads `enableTaiwanIMEFix`. |
| `0x0053445c` | `FUN_0053445c` | 23 | `ImeUi_UpdateColorAlpha` | library or compiler code | confirmed | DirectX ImeUi: ORs the translucency alpha into the five stored candidate and composition colours. Descriptive name. |
| `0x005344b5` | `FUN_005344b5` | 34 | `ImeUi_SetAppearance` | library or compiler code | confirmed | DirectX `ImeUi_SetAppearance`: copies the 140-byte appearance block and masks alpha from its colours. |
| `0x0053453a` | `FUN_0053453a` | 71 | `msvc_crt::toupper` | library or compiler code | confirmed | CRT `toupper`: ASCII path, else `__crtLCMapStringA` with `LCMAP_UPPERCASE`. |
| `0x005345e4` | `FUN_005345e4` | 192 | `msvc_crt::strtoxl` | library or compiler code | confirmed | CRT `strtoxl`: sign, base prefix, overflow flags, `errno` range error. |
| `0x0053472d` | `FUN_0053472d` | 7 | `msvc_crt::strtoul` | library or compiler code | confirmed | CRT `strtoul`: `strtoxl` with the unsigned flag. |
| `0x00534744` | `FUN_00534744` | 14 | `loadStringAsUInt` | loading | confirmed | Windows only; loads a string resource and converts it with `strtoul`. |
| `0x00534767` | `FUN_00534767` | 125 | `initIMEAppearance` | loading | confirmed | Windows only; reads the IME appearance from string resources 1 to 17 and passes it to `ImeUi_SetAppearance`. |
| `0x0053491b` | `FUN_0053491b` | 75 | `msvc_crt::strtok` | library or compiler code | confirmed | CRT `strtok`: delimiter bit table and a static scan pointer. |
| `0x00534a7c` | `FUN_00534a7c` | 289 | `ImeUi_Initialize` | library or compiler code | confirmed | DirectX `ImeUi_Initialize`: resolves the `imm32` entry points, code page and lead bytes. |
| `0x00534e06` | `FUN_00534e06` | 105 | `msvc_crt::_expandlocale` | library or compiler code | confirmed | CRT `_expandlocale`: `C` shortcut and the input/output caches around `__get_qualified_locale`. |
| `0x00534ef4` | `FUN_00534ef4` | 88 | `msvc_crt::_setlocale_set_cat` | library or compiler code | confirmed | CRT `_setlocale_set_cat`: expands, copies, runs the category's init and restores on failure. |
| `0x00534fea` | `FUN_00534fea` | 7 | `msvc_crt::_setlocale_set_cat_tail_0x534fea` | library or compiler code | confirmed | Split-off `return 0` path of `_setlocale_set_cat`. |
| `0x00534fee` | `FUN_00534fee` | 169 | `msvc_crt::setlocale` | library or compiler code | confirmed | CRT `setlocale`: category range check, `LC_` list parsing and `LC_ALL` loop. |
| `0x00535039` | `FUN_00535039` | 28 | `msvc_crt::__lc_strtolc` | library or compiler code | confirmed | CRT `__lc_strtolc`: splits a locale string into language, country and code page. |
| `0x005350d9` | `FUN_005350d9` | 13 | `ImeUi_SetSupportLevel` | library or compiler code | confirmed | DirectX `ImeUi_SetSupportLevel`: accepts 2 or 3, forces 3 for Korean, finalizes the composition string. |
| `0x00535119` | `FUN_00535119` | 47 | `ImeUi_CheckToggleState` | library or compiler code | confirmed | DirectX ImeUi `CheckToggleState`: keyboard layout, `ImmIsIME` and conversion mode set the IME state. |
| `0x0053513d` | `FUN_0053513d` | 17 | `msvc_crt::_strcats` | library or compiler code | confirmed | CRT `_strcats`: appends a variable number of strings with `strcat`. |
| `0x00535162` | `FUN_00535162` | 27 | `msvc_crt::__lc_lctostr` | library or compiler code | confirmed | CRT `__lc_lctostr`: the reverse of `__lc_strtolc`. |
| `0x005351b5` | `FUN_005351b5` | 45 | `msvc_crt::ProcessCodePage` | library or compiler code | confirmed | CRT `ProcessCodePage`: empty or `ACP`, `OCP`, else the number given. |
| `0x00535203` | `FUN_00535203` | 140 | `msvc_crt::__get_qualified_locale` | library or compiler code | confirmed | CRT `__get_qualified_locale`: picks `GetLocaleInfoA` by OS, resolves locale ids and code page. |
| `0x0053542b` | `FUN_0053542b` | 184 | `msvc_crt::__init_ctype` | library or compiler code | confirmed | CRT `__init_ctype`: builds the ctype tables for the current code page. |
| `0x005357e2` | `FUN_005357e2` | 12 | `initImeUiCallbacks` | loading | confirmed | Windows only; fills ImeUi's callback pointers (draw, `malloc`, `free`) before `initIME`. |
| `0x0053588f` | `FUN_0053588f` | 126 | `msvc_crt::_mbsicmp` | library or compiler code | confirmed | CRT `_mbsicmp`: lead bytes through `__crtLCMapStringA`, else `__strcmpi` without a code page. |
| `0x0053691e` | `FUN_0053691e` | 80 | `BFCPUSPEED::calcCPUSpeed` | loading | confirmed | Windows only; turns the elapsed ticks and cycles into MHz, rounded to a standard speed, for `GetCPUSpeed`. |
| `0x00536de0` | `FUN_00536de0` | 62 | `callEBUEula` | loading | confirmed | Windows only; loads the DLL named by a string resource and calls its `EBUEula` export. Descriptive name. |
| `0x00536e86` | `OOAnalyzer::ZTApp::meth_0x536e86` | 144 | `OOAnalyzer::ZTApp::doEULA` | loading | confirmed | Windows side of macOS `CZooTycoonApp::DoEULA`: loads three strings and shows the EULA; called three times at start. |
| `0x00536ffb` | `FUN_00536ffb` | 3 | `checkCD` | loading | confirmed | CD check: CD path from the registry, volume label compared with `MARINE`. In Ghidra this is a patched `return true`; see below. |
| `0x005370bc` | `FUN_005370bc` | 93 | `getCDPath` | loading | confirmed | Windows only; reads the `CDPath` registry value for `checkCD`. |
| `0x005371b3` | `FUN_005371b3` | 122 | `checkInstalledExpansions` | loading | confirmed | Matches macOS `checkInstalledExpansions`: registry probes set the installed-expansion flags. |
| `0x005381fd` | `OOAnalyzer::BFTile::meth_0x5381fd` | 38 | `msvc_std::set<string>::clear_0x5381fd` | library or compiler code | confirmed | Clears a `set<string>` in `BFApp::loadResDLLs`. |
| `0x0058b735` | `FUN_0058b735` | 9 | `ZTUI::cbuildinginfo::hide` | interface | confirmed | Hides element 0x15. One body for macOS `cbuildinginfo::init` and `hide`, which are identical; `ZTUI::init` and deselect call it. |
| `0x0058e9bb` | `FUN_0058e9bb` | 134 | `clickScenarioList` | interface | confirmed | Matches macOS `clickScenarioList`: busy cursor, picture and story by outcome, goal list; a `scenario::addCallbacks` entry. |
| `0x0058eafa` | `FUN_0058eafa` | 49 | `sIsUnlocked` | simulation logic | confirmed | Matches macOS `sIsUnlocked`: false when any key in the string vector has `sGetKey` above 1. |
| `0x0058eb28` | `OOAnalyzer::ZTScenarioMgr::meth_0x58eb28` | 40 | `OOAnalyzer::BFScenarioMgr::isUnlocked` | simulation logic | confirmed | Matches macOS `BFScenarioMgr::isUnlocked`: bounds check, step the map to the index, `sIsUnlocked`. |
| `0x0058eb9a` | `OOAnalyzer::ZTScenarioMgr::meth_0x58eb9a` | 13 | `OOAnalyzer::BFScenarioMgr::getPicture` | loading | confirmed | Matches macOS `BFScenarioMgr::getPicture`: config `getString` of the same two keys. |
| `0x0058ece4` | `FUN_0058ece4` | 12 | `ZTUI::scenario::init` | interface | confirmed | Matches macOS `ZTUI::scenario::init`: hides element 0x20, then `clickScenarioList(0)`. |
| `0x005fc552` | `FUN_005fc552` | 19 | `msvc_crt::__init_ctype_tail_0x5fc552` | library or compiler code | confirmed | Split-off tail of `__init_ctype` that frees its three temporary buffers and returns 1. |

The Ghidra program does not match the installed `zoo.exe` at `0x536ffb` to `0x5370bb`, the only difference in
`.text`. Ghidra has `return true` followed by `NOP`s; the file has the CD check, which calls `getCDPath`. Read the
file, not Ghidra, for this range.

## Stage 9: Close out

No target was left unknown. These were seen while identifying the targets and are not targets themselves.

| Address | Old name | New name | Category | Confidence | Evidence |
| --- | --- | --- | --- | --- | --- |
| `0x0048a922` | `OOAnalyzer::ZTScenarioMgr::meth_0x48a922` | `OOAnalyzer::BFScenarioMgr::getPictureWin` | loading | confirmed | Matches macOS: `getString` of `winpicture`; `clickScenarioList` calls it for a won scenario. |
| `0x0048a978` | `OOAnalyzer::ZTScenarioMgr::meth_0x48a978` | `OOAnalyzer::BFScenarioMgr::getStoryWin` | loading | confirmed | Matches macOS: `getString` of `winstory`, same caller and branch. |
| `0x0060005e` | `OOAnalyzer::ZTScenarioMgr::meth_0x60005e` | `OOAnalyzer::BFScenarioMgr::getPictureLose` | loading | confirmed | Matches macOS: `getString` of `losepicture`, lost branch. |
| `0x00600037` | `OOAnalyzer::ZTScenarioMgr::meth_0x600037` | `OOAnalyzer::BFScenarioMgr::getStoryLose` | loading | confirmed | Matches macOS: `getString` of `losestory`, lost branch. |
| `0x006000ac` | `OOAnalyzer::ZTScenarioMgr::meth_0x6000ac` | `OOAnalyzer::BFScenarioMgr::getPictureLocked` | loading | confirmed | Matches macOS: `getString` of `lockedpicture`, locked branch. |
| `0x00600085` | `OOAnalyzer::ZTScenarioMgr::meth_0x600085` | `OOAnalyzer::BFScenarioMgr::getStoryLocked` | loading | confirmed | Matches macOS: `getString` of `lockedstory`, locked branch. |
| `0x004cae17` | `OOAnalyzer::ZTScenarioMgr::meth_0x4cae17` | `OOAnalyzer::BFScenarioMgr::getName` | loading | confirmed | Matches macOS `getName(unsigned int)`: step the map to the index, return the name string id; called by `fillScenarioList`. Second function of that name. |
| `0x004cae6a` | `OOAnalyzer::ZTScenarioMgr::meth_0x4cae6a` | `OOAnalyzer::BFScenarioMgr::hasCompleted` | simulation logic | confirmed | Matches macOS `hasCompleted`: bounds check, step the map, `sIsCompleted`; called by `fillScenarioList`. |
| `0x004cae52` | `FUN_004cae52` | `sIsCompleted` | simulation logic | confirmed | Matches macOS `sIsCompleted`: `sGetKey` below 2; its only caller is `hasCompleted`. |
| `0x00537198` | `OOAnalyzer::cls_0x537198::meth_0x537198` | `OOAnalyzer::BFApp::setInstalledExpansion` | loading | confirmed | Same body as macOS: set or clear bits of the word at `+0x444`, which `getInstalledExpansion` reads; called by `checkInstalledExpansions`. |

## Porting list

The 78 simulation logic and loading targets. Stages are those of `orchestrator/plans/player-commands-plan.md`, except
"Standalone 9", which is Stage 9 of `orchestrator/plans/standalone-and-accuracy-plan.md`. Split-off `_tail_` blocks in
other categories are ported with their parent.

To port (42):

| Stage | Functions | Why there |
| --- | --- | --- |
| 2 | `UBEntry::UBEntry` `0x4f8b35` | Used by `ZTUndoBuffer::addAction`. |
| 3 | `BFMap::validateSelection_tail_0x489303` `0x489303`, `BFTile::hasSharedEntity` `0x4e04ee` | Parts of `validateSelection` and `checkFencePlacement`. |
| 4 | `ZTMapView::isObjectSurfacePlacement` `0x4dfae5` | Called by `setEntityPosition` (and `handleMouseMove`, Stage 6). |
| 7 | `ZTEcon::canAfford` `0x4fb08c` | Called by `cancelTerraform`; Stage 9 (`fillTank`) reuses it. |
| 10 | `ZTShowInfo::getMonthsOperating` `0x474d1f`, `getAverageReceipts` `0x474e4a`, `getAverageAttendance` `0x474e76`, `getAverageUpkeep` `0x474ea0` | Reached only from `ZTShowInfo::updateStats`, which the show panel runs. |
| 12 | `BFResourcePtr::reset` and `assign` at `0x41e5fb`, `0x41e604`, `0x4abfe3`, `0x4abfec`, `0x4ac02d`, `0x4ac036`, `0x4c6722`, `0x4c672b`, `0x4c6796`, `0x4c679f`; `ZLibBuffer::allocate` `0x40785e`; `ZLibControl::zBufferAlloc` `0x407898`; `BFResourceDir::find_tail_0x4bfde8` `0x4bfde8` | Resource lookup and reading. |
| 13 | `splitPath` `0x52b6d0` | Called by the `BFResourceMgr` constructor. |
| 14 | `sIsUnlocked` `0x58eafa`, `BFScenarioMgr::isUnlocked` `0x58eb28` | Only the scenario list calls them; no other stage covers it. `getName` `0x4cae17`, `hasCompleted` `0x4cae6a` and `sIsCompleted` `0x4cae52` go with them. |
| Standalone 9 | `instantiate` of `BFWorldMgr` `0x461047`, `ZTMegatileMgr` `0x463c91`, `ZTThoughtMgr` `0x4649aa`, `BFScriptMgr` `0x51df3f`, `ZTResearchMgr` `0x51e103`, `ZTShowMgr` `0x51f411`, `BFScenarioMgr` `0x5243e8`, `BFTerrainMgr` `0x5252ea`, `ZTMarketingMgr` `0x525657`, `BFAIMgr` `0x52585e`, `BFGameMgr` `0x527a6f` | Creating the managers a loaded zoo needs. |
| Standalone 9 | `BFTerrainTypeInfo::__as` `0x4633ed`, its constructors `0x523e33` and `0x5240b7`, `ZTAdvTerrainMgr::loadTextures_tail_0x5229c1` `0x5229c1` | Terrain type data. |
| Standalone 9 | `ZTAward::ZTAward_0x4bdf14` `0x4bdf14`, `checkInstalledExpansions` `0x5371b3` (with `BFApp::setInstalledExpansion` `0x537198`) | Award and expansion data that decide what loads. |

Not to port (36): none of these holds simulation state. The platform layer (standalone Stage 10) replaces or drops
them.

| Group | Functions |
| --- | --- |
| UI layouts and their config reads (10) | `UIElement::load` `0x4d2fdb`, `stringToPos` `0x4d3174` and `0x4d2e2c`, `stringToSize` `0x4d322a`; `UIButton::load_tail` `0x4d2e3a`; `UILayout::load` `0x50f720`, `loadInfo` `0x50fe71`; `BFConfigFile::getIntIfPresent` `0x4d3d0f`, `getStringIfPresent` `0x50fc7e`; `BFUIMgr::instantiate` `0x51dee9` |
| Menu and scenario screen content (5) | `findMaps` `0x512c97`, `mapInfo_t::mapInfo_t` `0x513273`, `parseConfig` `0x514b27`, `BFScenarioMgr::getStory` `0x4f0497`, `getPicture` `0x58eb9a` |
| Images, cursors and drawing setup (10) | `GXDynamicLLE` tails `0x4ac023`, `0x4ac06d`, `0x4ad060`; `ZTMiniMap::load_tail` `0x5210f8`; `loadImage` `0x5232ad`, `0x52330a`, `0x523482`; `BFApp::loadBitmap` `0x52ad73`, `loadCursor` `0x4d4071`; `GXGraphicsMgr::instantiate` `0x533fe6` |
| Sound setup (1) | `BFSoundMgr::instantiate` `0x527f39` |
| Input method (4) | `initIME` `0x534288`, `loadStringAsUInt` `0x534744`, `initIMEAppearance` `0x534767`, `initImeUiCallbacks` `0x5357e2` |
| CPU speed, EULA and CD check (6) | `startTiming` `0x533cc0`, `calcCPUSpeed` `0x53691e`, `callEBUEula` `0x536de0`, `ZTApp::doEULA` `0x536e86`, `checkCD` `0x536ffb`, `getCDPath` `0x5370bc` |

## Named since the call graph export

| Address | Export name | Current name |
| --- | --- | --- |
| `0x004017a2` | `OOAnalyzer::BFTile::meth_0x4017a2` | `msvc_std::list<uint>::clear_0x4017a2` |
| `0x004024d3` | `OOAnalyzer::BFConfigFile::meth_0x4024d3` | `msvc_std::tree24::destructor_0x4024d3` |
| `0x00403d90` | `FUN_00403d90` | `msvc_crt::memcpy` |
| `0x00403de4` | `switchD_00403fd5::caseD_0` | `msvc_crt::memcpy_tail_0x403de4` |
| `0x00404057` | `FUN_00404057` | `msvc_crt::_lseek` |
| `0x00405975` | `FUN_00405975` | `msvc_crt::strlen` |
| `0x0040604f` | `FUN_0040604f` | `msvc_crt::_output` |
| `0x004060ba` | `switchD_004060b3::caseD_0` | `msvc_crt::output_tail_0x4060ba` |
| `0x0040612a` | `FUN_0040612a` | `msvc_crt::write_string` |
| `0x0040618a` | `FUN_0040618a` | `msvc_crt::output_tail_0x40618a` |
| `0x0040620d` | `FUN_0040620d` | `msvc_crt::write_multi_char` |
| `0x004066cc` | `FUN_004066cc` | `msvc_crt::output_tail_0x4066cc` |
| `0x0040677d` | `FUN_0040677d` | `msvc_crt::output_tail_0x40677d` |
| `0x00406853` | `FUN_00406853` | `msvc_crt::_aullrem` |
| `0x0040c429` | `OOAnalyzer::cls_0x40c429::cls_0x40c429` | `GXLLEAnim::copy_ctor_0x40c429` |
| `0x0040c495` | `OOAnalyzer::cls_0x40c495::meth_0x40c495` | `BFResource::setHandle_0x40c495` |
| `0x0040c4cb` | `FUN_0040c4cb` | `GXLLEAnim::copy_ctor_tail_0x40c4cb` |
| `0x0040da57` | `OOAnalyzer::BFConfigFile::meth_0x40da57` | `msvc_std::tree24::clear_0x40da57` |
| `0x0040dc83` | `FUN_0040dc83` | `msvc_crt::_alloca_probe` |
| `0x0040e8e2` | `FUN_0040e8e2` | `msvc_crt::_mbschr` |
| `0x0040fd46` | `msvc_std::tree::meth_0x40fd46` | `msvc_std::tree24::_Erase_0x40fd46` |
| `0x0043f537` | `FUN_0043f537` | `GXMixerLink::copy_0x43f537` |
| `0x00452a48` | `OOAnalyzer::ZTScenarioTimer::meth_0x452a48` | `msvc_std::pair<string,u32>::ctor_0x452a48` |
| `0x004775a0` | `FUN_004775a0` | `msvc_crt::_write` |
| `0x004b14e7` | `FUN_004b14e7` | `msvc_crt::output_tail_0x4b14e7` |
| `0x004bc00b` | `FUN_004bc00b` | `msvc_crt::__tzset` |
| `0x004bc019` | `FUN_004bc019` | `msvc_crt::__loctotime_t` |
| `0x004c6543` | `FUN_004c6543` | `msvc_crt::_getbuf` |
| `0x004d4b7f` | `OOAnalyzer::cls_0x635570::virt_meth_0x4d4b7f` | `OOAnalyzer::UIListBox::setScrollBar` |
| `0x004d4d86` | `virt_meth_0x4d4d86` | `OOAnalyzer::UIText::setScrollBar_0x4d4d86` |
| `0x004f216c` | `OOAnalyzer::AI_cls_0x404fd6::meth_0x4f216c` | `msvc_std::basic_string<>::assign_cstr_0x4f216c` |
| `0x004f299f` | `FUN_004f299f` | `msvc_crt::memset` |
| `0x00509176` | `OOAnalyzer::ZTMapView::meth_0x509176` | `OOAnalyzer::ZTMapView::removeHighlightedEntity` |
| `0x0050bf8d` | `OOAnalyzer::ZTMapView::meth_0x50bf8d` | `OOAnalyzer::ZTMapView::confirmRemove` |
| `0x00516faa` | `FUN_00516faa` | `ZTUI::filterinfo::addCallbacks` |
| `0x0052a2d6` | `FUN_0052a2d6` | `OOAnalyzer::PoolAlloc::allocate_0x52a2d6` |
| `0x00533817` | `FUN_00533817` | `msvc_crt::strcmp` |
| `0x00533948` | `FUN_00533948` | `msvc_crt::strcpy` |
| `0x00611487` | `FUN_00611487` | `ZTUI::tankmodify::drainTank` |
