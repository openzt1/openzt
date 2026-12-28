# Known test-state leaks

Open investigations into state the battery leaves behind. Linked from `docs/reimplementation-tests.md`.

**Ripple entities from `setWaterPurity`, `updateTankInfo` and the ripple tests (workaround in place, cause not found).** These
tests leave about 11,000 extra ripple entities in the world: the entity count goes from 3,646 to 14,452 across
`ZTTANKEXHIBIT_SET_WATER_PURITY_MATCHES_REAL_LIVE` (+4,004), `..._DRAIN_TANK_DESTRUCTIVE_BRANCHES_MATCH_REAL_LIVE` (+100),
`..._SPARKLES_AND_RIPPLES_MATCH_REAL_LIVE` (+696), `..._WALLS_FILTER_AND_TRANSIENTS_MATCH_REAL_LIVE` (+546),
`..._SET_WATER_CLEAN_MATCHES_REAL_LIVE` (+4,004) and `..._UPDATE_TANK_INFO_MATCHES_REAL_LIVE` (+1,456). Every new entity has the
tank's cached ripple type (tank `+0x1c0`), and none is ever removed from the entity array.
- *Effect:* every later test that walks the world's entities is slower. `ZTHABITATMGR_ENTITY_PLACED_SMOKE_LIVE` takes 0.1s on a
  fresh zoo and 8s after them (about 400M scenery type checks).
- *What does not clear them:* retiring the new ripples one by one the way the tank does (`setIsRemoved(true, false)`, then the
  destroy slot `+0xcc`); `ZTWorldMgr::update` ticks (1, 2 and 5 of 55 ms); `REMOVE_TRANSIENTS` then
  `RESTORE_ALL_TANK_OWNED_TRANSIENTS`. Only a zoo reload does, so `RELOAD_TEST_ZOO_AFTER_TANK_TESTS` follows the last tank test.
- *Not known:* whether this is real behaviour (vanilla and the port both add ripples that nothing removes when `setWaterPurity`
  crosses the murky/pure thresholds repeatedly without the world ticking), a port difference, or only an artifact of the tests'
  probe sequences. Every one of these tests runs vanilla and the port in the same process, so the leak has never been attributed
  to one side. To find out: run one of them with the port's `ZTTankExhibit` detours switched off (`OPENZT_DETOURS_OFF`) and
  watch the entity count with `OPENZT_TEST_STATE_DIFF=1`, then do the same with only the port running. If real play leaks
  ripples the same way, that is a bug to port faithfully or fix, not just a test artifact.
- *A test added after the reload that leaves entities behind,* or a new test among the tank tests, should be checked with
  `OPENZT_TEST_STATE_DIFF=1`.

**`ZTSCENERYSUBTYPES_TANK_FILTER_CHANGE_CHARACTERISTIC` is slow after earlier tests (cause not found).** It takes under 0.1s
alone but 4-9s in the serial run, and 4-5s in the shard that runs only the "late" (no live zoo) tests. It runs before the zoo
loads, so the tank tests and the reload above are not involved: some earlier late test leaves state it is slow on. The state
diff does not cover tests before `LOAD_LIVE_ZOO`, so nothing says what changed. Next step: a prefix bisect over the late tests
(see above), then compare the world's entity count and the filter's own lists before and after the culprit.
