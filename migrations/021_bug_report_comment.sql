-- Поле admin_comment для баг-репортов: пометка администратора при принятии решения.
ALTER TABLE bug_reports ADD COLUMN admin_comment TEXT NOT NULL DEFAULT '';