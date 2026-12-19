import { db } from "./db";

export function fetchUser(id: number) {
  return db.find(id);
}

export function saveUser(user: User, force: boolean) {
  if (!force && !validateEmail(user.email)) throw new Error("bad email");
  return db.save(user);
}

const admin = fetchUser(1);

function validateEmail(email: string) {
  return email.includes("@");
}
