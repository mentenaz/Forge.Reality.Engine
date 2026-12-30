"""Writes a SQLite database's tables, columns and foreign keys as the schema
JSON the viewers read. The database is opened read-only, and only its
structure is read: no rows of your data.

    python examples/schemas/export_sqlite.py your.sqlite ../my.schema.json

Keep the result outside this repository, which is public.
"""

import json
import pathlib
import sqlite3
import sys


def quoted(name):
    return '"' + name.replace('"', '""') + '"'


def export(database):
    uri = pathlib.Path(database).resolve().as_uri() + "?mode=ro"
    connection = sqlite3.connect(uri, uri=True)
    try:
        names = [
            row[0]
            for row in connection.execute(
                "SELECT name FROM sqlite_master WHERE type = 'table' "
                "AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name"
            )
        ]
        tables, keys = [], []
        for name in names:
            info = connection.execute(f"PRAGMA table_info({quoted(name)})").fetchall()
            tables.append(
                {"name": name, "columns": [{"name": c[1], "type": c[2]} for c in info]}
            )
            # A key of several columns is shown by its first.
            for key in connection.execute(f"PRAGMA foreign_key_list({quoted(name)})"):
                if key[1] == 0:
                    keys.append((name, key[2], key[3], key[4]))
    finally:
        connection.close()

    columns = {t["name"].lower(): t for t in tables}
    relations, skipped = [], 0
    for child, parent, child_column, parent_column in keys:
        target = columns.get(parent.lower())
        if target is None:
            skipped += 1
            continue
        # SQLite lets a key leave out the column, meaning the primary key, and
        # does not mind about capitals.
        wanted = (parent_column or "id").lower()
        found = [c["name"] for c in target["columns"] if c["name"].lower() == wanted]
        if not found:
            skipped += 1
            continue
        relations.append(
            {
                "from_table": target["name"],
                "from_column": found[0],
                "to_table": child,
                "to_column": child_column,
            }
        )
    return {"tables": tables, "relations": relations}, skipped


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: export_sqlite.py <database> <output.json>")
    schema, skipped = export(sys.argv[1])
    pathlib.Path(sys.argv[2]).write_text(json.dumps(schema, indent=1), encoding="utf-8")
    print(
        f"{len(schema['tables'])} tables, {len(schema['relations'])} relations"
        + (f", {skipped} foreign keys pointing at nothing left out" if skipped else "")
    )


if __name__ == "__main__":
    main()
