-- Migration 0033: Weekly Schedules and Timetable System

CREATE TABLE IF NOT EXISTS schedule (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT,
    is_main INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS schedule_item (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    schedule_id INTEGER NOT NULL REFERENCES schedule(id) ON DELETE CASCADE,
    day_of_week INTEGER NOT NULL, -- 1=Monday, 2=Tuesday, 3=Wednesday, 4=Thursday, 5=Friday, 6=Saturday, 7=Sunday
    title TEXT NOT NULL,
    start_time TEXT NOT NULL,     -- '06:00'
    end_time TEXT NOT NULL,       -- '07:30'
    time_period TEXT NOT NULL DEFAULT 'morning', -- 'morning' or 'afternoon'
    staff_id INTEGER REFERENCES staff(id) ON DELETE SET NULL,
    custom_trainer_name TEXT,
    room TEXT,
    color TEXT DEFAULT '#3b82f6',
    capacity INTEGER,
    notes TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_schedule_is_main ON schedule(is_main);
CREATE INDEX IF NOT EXISTS idx_schedule_item_lookup ON schedule_item(schedule_id, day_of_week);
CREATE INDEX IF NOT EXISTS idx_schedule_item_time ON schedule_item(schedule_id, time_period);

-- Seed initial Main Schedule if none exists
INSERT INTO schedule (name, description, is_main, is_active)
SELECT 'Main Schedule', 'Primary gym weekly timetable and class schedule', 1, 1
WHERE NOT EXISTS (SELECT 1 FROM schedule);
