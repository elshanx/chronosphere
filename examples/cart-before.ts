class Cart {
  items: Item[] = [];

  add(item: Item) {
    this.items.push(item);
  }

  clear() {
    this.items = [];
  }
}
