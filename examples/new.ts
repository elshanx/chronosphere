function fetchUser(id: number, force: boolean) {
  return db.find(id);
}
