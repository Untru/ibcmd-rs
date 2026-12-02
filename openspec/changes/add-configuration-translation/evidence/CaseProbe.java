import com.e1c.langtool.TranslationKey;
import com.e1c.langtool.settings.FeatureSettings;
import com.e1c.langtool.storage.properties.StringDictionaryData;

class CaseProbe {
    record Key(String value) implements TranslationKey {
        public FeatureSettings getFeatureSettings() {
            return null;
        }

        public String getValue() {
            return value;
        }
    }

    public static void main(String[] args) {
        for (boolean caseSensitive : new boolean[] { true, false }) {
            var dictionary = new StringDictionaryData(caseSensitive, true, "");
            dictionary.setTranslation(new Key("  Заказ  "), "Order", "");
            dictionary.setTranslation(new Key("Empty"), "", "");
            System.out.printf("caseSensitive=%s exact=%s lower=%s empty=[%s] missing=%s%n",
                caseSensitive,
                dictionary.getTranslation(new Key("Заказ")),
                dictionary.getTranslation(new Key("заказ")),
                dictionary.getTranslation(new Key("Empty")),
                dictionary.getTranslation(new Key("Missing")));
        }
    }
}
