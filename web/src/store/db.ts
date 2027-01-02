/** IndexedDB storage shared by the query cache, outbox and offline pins. */

import { type DBSchema, type IDBPDatabase, openDB } from "idb";
import type { OutboxOp } from "./outboxFormat";

/** A book file pinned for offline reading on this device. */
export interface PinRecord {
  bookId: string;
  /** Size of the EPUB file in bytes. */
  size: number;
  /** Cover extension when the book has a cover. */
  coverExt: string | null;
  /** When the book was pinned, in Unix milliseconds. */
  pinnedAt: number;
}

/** A parsed-book snapshot the engine can restore instead of parsing again. */
export interface SnapshotRecord {
  key: string;
  bookId: string;
  engine: string;
  data: string;
  savedAt: number;
}

/** Page measurements for one section under one layout. */
export interface MeasuresRecord {
  key: string;
  bookId: string;
  engine: string;
  section: number;
  data: unknown;
  savedAt: number;
}

export interface LibrisDB extends DBSchema {
  outbox: {
    key: number;
    value: OutboxOp;
  };
  pins: {
    key: string;
    value: PinRecord;
  };
  kv: {
    key: string;
    value: unknown;
  };
  snapshots: {
    key: string;
    value: SnapshotRecord;
  };
  measures: {
    key: string;
    value: MeasuresRecord;
  };
}

const DB_NAME = "libris";
const DB_VERSION = 2;

let opening: Promise<IDBPDatabase<LibrisDB>> | null = null;

/** Open the shared IndexedDB database, creating the stores on first use. */
export function getDb(): Promise<IDBPDatabase<LibrisDB>> {
  opening ??= openDB<LibrisDB>(DB_NAME, DB_VERSION, {
    upgrade(db) {
      if (!db.objectStoreNames.contains("outbox")) {
        db.createObjectStore("outbox", { keyPath: "seq", autoIncrement: true });
      }
      if (!db.objectStoreNames.contains("pins")) {
        db.createObjectStore("pins", { keyPath: "bookId" });
      }
      if (!db.objectStoreNames.contains("kv")) {
        db.createObjectStore("kv");
      }
      if (!db.objectStoreNames.contains("snapshots")) {
        db.createObjectStore("snapshots", { keyPath: "key" });
      }
      if (!db.objectStoreNames.contains("measures")) {
        db.createObjectStore("measures", { keyPath: "key" });
      }
    },
  });
  return opening;
}
