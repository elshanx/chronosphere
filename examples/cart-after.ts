class Cart {
  items: Item[] = [];

  add(item: Item) {
    this.items.push(item);
  }

  total(): number {
    let sum = 0;
    for (const item of this.items) {
      sum += item.price * item.qty;
    }
    return sum;
  }
}
