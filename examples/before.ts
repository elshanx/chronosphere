import { db } from "./db";

function validateEmail(email: string) {
  return email.includes("@");
}

export function getUser(id: number) {
  return db.find(id);
}

export function saveUser(user: User) {
  if (!validateEmail(user.email)) throw new Error("bad email");
  return db.save(user);
}

const admin = getUser(1);
