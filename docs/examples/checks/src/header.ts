import { t } from "./i18n";

export const header = (user: User, cart: Cart) => [
  t("account.greeting", { name: user.name }),
  t("cart.summary"),
  t("navigation.sign_out"),
];
