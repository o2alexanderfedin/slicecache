-- The fixed test of the SQLite profile of cmake-front.sh: the shell (sqlite3d) runs this script
-- on a new database file. Each check prints "checkN|1" when it passes.
CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT, c REAL);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1000)
  INSERT INTO t SELECT i, printf('row%04d', i), i * 0.5 FROM n;
CREATE INDEX tb ON t(b);
SELECT 'check1', count(*) = 1000 FROM t;
SELECT 'check2', sum(a) = 500500 FROM t;
SELECT 'check3', (SELECT a FROM t WHERE b = 'row0500') = 500;
SELECT 'check4', (SELECT group_concat(a) FROM (SELECT a FROM t ORDER BY a DESC LIMIT 3)) = '1000,999,998';
SELECT 'check5', json_extract('{"x":[1,2,3]}', '$.x[2]') = 3;
SELECT 'check6', upper('abc') = 'ABC' AND length('slicecache') = 10;
SELECT 'check7', round(sqrt(16.0)) = 4;
SELECT 'check8', strftime('%Y-%m-%d', '2024-02-28', '+1 day') = '2024-02-29';
BEGIN;
DELETE FROM t WHERE a > 900;
ROLLBACK;
SELECT 'check9', count(*) = 1000 FROM t;
UPDATE t SET c = c * 2 WHERE a <= 10;
SELECT 'check10', (SELECT sum(c) FROM t WHERE a <= 10) = 55.0;
SELECT 'check11', (SELECT integrity_check FROM pragma_integrity_check) = 'ok';
SELECT 'check12', (SELECT count(*) FROM t AS x JOIN t AS y ON x.a = y.a + 1) = 999;
