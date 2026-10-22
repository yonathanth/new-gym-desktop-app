-- Clears the "missing from the terminal" backlog.
--
-- These were produced by a timed sweep that inferred absence from silence: it asked
-- the terminal for its roster, then flagged everyone the device had not reported
-- before the next sweep. The device was in fact answering all along, on
-- /iclock/querydata rather than /iclock/cdata, so the app discarded the reply and
-- concluded its entire membership was missing.
--
-- Both causes are gone: the reply is now read, and absence is no longer inferred on a
-- timer. What remains are findings about people who were never actually missing.
UPDATE device_drift
   SET state = 'resolved'
 WHERE kind = 'missing_on_device'
   AND state = 'open';
