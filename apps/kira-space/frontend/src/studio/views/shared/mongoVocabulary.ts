// Operator table shared with the console's Mongo completion source. Only find()'s filter document is reachable;
// aggregation-stage operators are out of scope.
export const MONGO_QUERY_OPERATORS: readonly string[] = [
  '$eq',
  '$ne',
  '$gt',
  '$gte',
  '$lt',
  '$lte',
  '$in',
  '$nin',
  '$exists',
  '$type',
  '$regex',
  '$options',
  '$and',
  '$or',
  '$nor',
  '$not',
  '$all',
  '$elemMatch',
  '$size',
];

// The six BSON constructors engine/adapters/mongo/literal.ts can build, offered in the filter bar and console. Each
// inserts a call with an empty argument, caret inside it (`caretOffsetFromEnd`).
export interface MongoValueConstructor {
  name: string;
  insert: string;
  caretOffsetFromEnd: number;
}

export const MONGO_VALUE_CONSTRUCTORS: readonly MongoValueConstructor[] = [
  { name: 'ObjectId', insert: "ObjectId('')", caretOffsetFromEnd: 2 },
  { name: 'ISODate', insert: "ISODate('')", caretOffsetFromEnd: 2 },
  { name: 'Date', insert: "Date('')", caretOffsetFromEnd: 2 },
  { name: 'NumberLong', insert: "NumberLong('')", caretOffsetFromEnd: 2 },
  { name: 'NumberInt', insert: 'NumberInt()', caretOffsetFromEnd: 1 },
  { name: 'NumberDecimal', insert: "NumberDecimal('')", caretOffsetFromEnd: 2 },
];
