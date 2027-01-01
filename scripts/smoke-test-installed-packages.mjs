import { startPesa } from "@pesa-playground/test";

const pesa = await startPesa();
try {
  const health = await pesa.health();
  if (health.status !== "ok" || health.runtime_kind !== "test-runtime") {
    throw new Error(`Unexpected health response: ${JSON.stringify(health)}`);
  }

  const user = await pesa.createUser({
    name: "Package Smoke",
    phone: "254700000003",
    balance: 100,
    pin: "1234",
  });
  const users = await pesa.getUsers();
  if (!users.some((entry) => entry.phone === user.phone)) {
    throw new Error("Installed package did not return the created user");
  }

  console.log(`installed package smoke ok: ${pesa.url}`);
} finally {
  await pesa.stop();
}
