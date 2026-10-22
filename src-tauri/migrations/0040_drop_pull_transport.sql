-- The "this computer connects to the device" option was never implemented: `pull`
-- existed only as an accepted string, and a terminal configured that way started
-- nothing at all — no listener, no client, silence.
--
-- Pull would need the ZK standalone SDK (binary over TCP 4370, and on Windows a
-- registered 32-bit COM DLL on every gym PC), and it cannot buffer scans while the
-- computer is off. Push is strictly better for this product, so the option is gone
-- rather than left as a trap.
UPDATE device_terminal
SET transport = 'push',
    updated_at = CURRENT_TIMESTAMP
WHERE transport <> 'push';
