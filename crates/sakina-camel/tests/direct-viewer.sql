SELECT 1 FROM relationships
WHERE tenant = ? AND object_kind = ? AND object_id = ?
  AND relation = 'viewer' AND subject_kind = 'user'
  AND subject_id = ? AND subject_relation IS NULL
