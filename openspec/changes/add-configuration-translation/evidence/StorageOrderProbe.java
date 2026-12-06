import com.e1c.langtool.ContextTranslationKey;
import com.e1c.langtool.internal.storage.ProjectTranslationReader;
import com.e1c.langtool.settings.FeatureSettings;
import com.e1c.langtool.storage.ITranslationStorageManager;
import com.e1c.langtool.storage.StorageID;
import com.e1c.langtool.storage.ITranslationStorageProvider.ContextStorage;
import com.e1c.langtool.storage.ITranslationStorageProvider.DictionaryStorage;
import com.e1c.langtool.storage.ITranslationStorageProvider.Storage;
import com.e1c.langtool.storage.model.ProjectStorageSettings;
import com.e1c.langtool.storage.model.StorageSettingsUtils;
import java.lang.reflect.Proxy;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.concurrent.locks.ReentrantReadWriteLock;
import sun.reflect.ReflectionFactory;

class StorageOrderProbe {
    private static final String CONTEXT = "context:interface";
    private static final String DICTIONARY = "dictionary:common-interface";

    private static final FeatureSettings FEATURE = proxy(FeatureSettings.class, (method, args) -> switch (method) {
        case "getName", "getPresentation" -> "NStr";
        case "isInterface" -> true;
        default -> false;
    });
    private static final ContextTranslationKey KEY =
        proxy(ContextTranslationKey.class, (method, args) -> switch (method) {
            case "getValue" -> "Order %1";
            case "getFeatureSettings" -> FEATURE;
            default -> throw new AssertionError(method);
        });

    private static final String SETTINGS = """
        context:
          interface:
            file_extension: lstr
        dictionary:
          common-interface:
            file_extension: lsdict
            file_path: common
        read:
          - %s
          - %s
        """;

    public static void main(String[] args) throws ReflectiveOperationException {
        check(CONTEXT, DICTIONARY, "Comanda %1", "Rezerva %1", "Comanda %1");
        check(DICTIONARY, CONTEXT, "Comanda %1", "Rezerva %1", "Rezerva %1");
        check(CONTEXT, DICTIONARY, "", "Rezerva %1", "Rezerva %1");
        check(CONTEXT, DICTIONARY, null, "Rezerva %1", "Rezerva %1");
        check(DICTIONARY, CONTEXT, "Comanda %1", "", "Comanda %1");
    }

    private static void check(String first, String second, String context, String common,
                              String expected) throws ReflectiveOperationException {
        var yaml = StorageSettingsUtils.createNewLoadYaml();
        ProjectStorageSettings settings = yaml.loadAs(
            SETTINGS.formatted(first, second), ProjectStorageSettings.class);
        var ordered = settings.getReadStorageSettings();
        var ids = ordered.stream().map(setting -> setting.getStorageId().toString()).toList();
        if (!ids.equals(List.of(first, second)) || !ordered.stream().allMatch(
                setting -> StorageSettingsUtils.canStoreFeature(setting, FEATURE))) {
            throw new AssertionError("The two stores must be eligible in configured order: " + ids);
        }

        Map<StorageID, Storage> sources = Map.of(
            StorageID.create(CONTEXT), storage(ContextStorage.class, Storage.Type.CONTEXT, context),
            StorageID.create(DICTIONARY), storage(DictionaryStorage.class, Storage.Type.COMMON, common));
        var manager = proxy(ITranslationStorageManager.class, (method, args) -> {
            if (!method.equals("getStorage")) throw new AssertionError(method);
            return Objects.requireNonNull(sources.get(args[1]));
        });

        // The normal constructor requires the EDT OSGi container. Replace its
        // workspace services and exercise the unmodified reader against the two inputs.
        var constructor = ReflectionFactory.getReflectionFactory().newConstructorForSerialization(
            ProjectTranslationReader.class, Object.class.getDeclaredConstructor());
        var reader = (ProjectTranslationReader) constructor.newInstance();
        set(reader, "lock", new ReentrantReadWriteLock());
        set(reader, "storageSettings", ordered);
        set(reader, "storageManager", manager);
        var chosen = reader.getStoredTranslation(KEY, null);
        if (!expected.equals(chosen)) {
            throw new AssertionError(ids + " expected " + expected + " but got " + chosen);
        }
        System.out.printf("%s first, context=[%s], common=[%s] => %s%n",
            first, context, common, chosen);
    }

    private static <T extends Storage> T storage(Class<T> contract, Storage.Type type, String value) {
        return proxy(contract, (method, args) -> switch (method) {
            case "getType" -> type;
            case "getTranslation" -> {
                if (args[0] != KEY) throw new AssertionError("unexpected key");
                yield value;
            }
            default -> throw new AssertionError(method);
        });
    }

    private static <T> T proxy(Class<T> contract, java.util.function.BiFunction<String, Object[], Object> invoke) {
        return contract.cast(Proxy.newProxyInstance(contract.getClassLoader(), new Class<?>[] {contract},
            (self, method, args) -> invoke.apply(method.getName(), args)));
    }

    private static void set(ProjectTranslationReader reader, String name, Object value)
            throws ReflectiveOperationException {
        var field = ProjectTranslationReader.class.getDeclaredField(name);
        field.setAccessible(true);
        field.set(reader, value);
    }
}
